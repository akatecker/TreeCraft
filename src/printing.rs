//! Prints a drawing on one sheet, through the print dialog of the system.
//!
//! The sheet keeps its size if the paper is large enough, otherwise it is made smaller; a
//! drawing that is wider than high is turned if the paper stands upright.

/// Asks for the printer and prints. `false` if the user changed their mind. Only for the
/// thread of the window.
pub fn print(svg: &str, title: &str) -> Result<bool, String> {
    system::print(svg, title)
}

#[cfg(target_os = "macos")]
mod system {
    use objc2::{AllocAnyThread, MainThreadMarker};
    use objc2_app_kit::NSPrintInfo;
    use objc2_foundation::{NSData, NSString};
    use objc2_pdf_kit::{PDFDocument, PDFPrintScalingMode};

    pub fn print(svg: &str, title: &str) -> Result<bool, String> {
        let main = MainThreadMarker::new().ok_or("main thread")?;
        let pdf = NSData::with_bytes(&crate::render::pdf_from_svg(svg)?);
        let document = unsafe { PDFDocument::initWithData(PDFDocument::alloc(), &pdf) }.ok_or("PDFDocument")?;
        let info = NSPrintInfo::sharedPrintInfo();
        let job = unsafe { document.printOperationForPrintInfo_scalingMode_autoRotate(Some(&info), PDFPrintScalingMode::PageScaleDownToFit, true, main) }.ok_or("NSPrintOperation")?;
        job.setJobTitle(Some(&NSString::from_str(title)));
        Ok(job.runOperation())
    }
}

#[cfg(windows)]
mod system {
    use std::ptr::null;

    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteDC, GDI_ERROR, GetDeviceCaps, HDC, HORZRES, LOGPIXELSX, LOGPIXELSY, SRCCOPY, StretchDIBits, VERTRES};
    use windows_sys::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
    use windows_sys::Win32::UI::Controls::Dialogs::{CommDlgExtendedError, PD_NOPAGENUMS, PD_NOSELECTION, PD_RETURNDC, PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGW, PrintDlgW};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

    /// As many pixels as A4 has at 600 dots per inch.
    const MAX_PIXELS: f32 = 36_000_000.0;
    /// Rows sent at once; some printers do not take a whole page in one piece.
    const ROWS: usize = 256;

    pub fn print(svg: &str, title: &str) -> Result<bool, String> {
        let mut dialog: PRINTDLGW = unsafe { std::mem::zeroed() };
        dialog.lStructSize = size_of::<PRINTDLGW>() as u32;
        dialog.hwndOwner = unsafe { GetActiveWindow() };
        dialog.Flags = PD_RETURNDC | PD_NOPAGENUMS | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE;
        dialog.nCopies = 1;
        let chosen = unsafe { PrintDlgW(&mut dialog) } != 0;
        let code = if chosen { 0 } else { unsafe { CommDlgExtendedError() } };
        let result = match (chosen, code) {
            (true, _) => draw(dialog.hDC, svg, title, None).map(|()| true),
            (false, 0) => Ok(false),
            (false, code) => Err(format!("PrintDlg 0x{code:X}")),
        };
        unsafe {
            if !dialog.hDC.is_null() {
                DeleteDC(dialog.hDC);
            }
            GlobalFree(dialog.hDevMode);
            GlobalFree(dialog.hDevNames);
        }
        result
    }

    fn wide(text: &str) -> Vec<u16> {
        text.chars().filter(|c| *c != '\0').collect::<String>().encode_utf16().chain([0]).collect()
    }

    /// One sheet on this printer, or into this file.
    pub fn draw(printer: HDC, svg: &str, title: &str, file: Option<&str>) -> Result<(), String> {
        let tree = crate::render::parse(svg)?;
        let caps = |index: u32| unsafe { GetDeviceCaps(printer, index as i32) } as f32;
        let (paper_w, paper_h, dpi_x, dpi_y) = (caps(HORZRES), caps(VERTRES), caps(LOGPIXELSX), caps(LOGPIXELSY));
        if !(paper_w >= 1.0 && paper_h >= 1.0 && dpi_x >= 1.0 && dpi_y >= 1.0) {
            return Err("GetDeviceCaps".into());
        }
        // The sheet in inches (a drawing counts 96 to the inch), as it lies on the paper.
        let (w, h) = (tree.size().width() / 96.0, tree.size().height() / 96.0);
        let turned = (w > h) != (paper_w / dpi_x > paper_h / dpi_y) && w != h;
        let (sheet_w, sheet_h) = if turned { (h, w) } else { (w, h) };
        let fit = (paper_w / dpi_x / sheet_w).min(paper_h / dpi_y / sheet_h).min(1.0);
        let (wide_px, high_px) = ((sheet_w * fit * dpi_x).max(1.0), (sheet_h * fit * dpi_y).max(1.0));
        let (left, top) = ((paper_w - wide_px) / 2.0, (paper_h - high_px) / 2.0);

        let dots = (wide_px / sheet_w).max(high_px / sheet_h).min((MAX_PIXELS / (w * h)).sqrt());
        let pixels = crate::render::pixels(&tree, dots / 96.0)?;
        let (pw, ph) = (pixels.width() as usize, pixels.height() as usize);
        let source = pixels.data();
        let (columns, rows) = if turned { (ph, pw) } else { (pw, ph) };

        let (name, output) = (wide(title), file.map(wide));
        let job = DOCINFOW { cbSize: size_of::<DOCINFOW>() as i32, lpszDocName: name.as_ptr(), lpszOutput: output.as_ref().map_or(null(), |f| f.as_ptr()), lpszDatatype: null(), fwType: 0 };
        if unsafe { StartDocW(printer, &job) } <= 0 {
            return Err("StartDoc".into());
        }
        let page = || -> Result<(), &str> {
            if unsafe { StartPage(printer) } <= 0 {
                return Err("StartPage");
            }
            let mut strip = vec![0u8; columns * ROWS * 4];
            for first in (0..rows).step_by(ROWS) {
                let count = ROWS.min(rows - first);
                for y in 0..count {
                    for x in 0..columns {
                        // Turned to the left: the top of the drawing lies at the left edge.
                        let (sx, sy) = if turned { (pw - 1 - (first + y), x) } else { (x, first + y) };
                        let from = (sy * pw + sx) * 4;
                        let to = (y * columns + x) * 4;
                        strip[to] = source[from + 2];
                        strip[to + 1] = source[from + 1];
                        strip[to + 2] = source[from];
                    }
                }
                let mut head: BITMAPINFO = unsafe { std::mem::zeroed() };
                head.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: columns as i32, biHeight: -(count as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..unsafe { std::mem::zeroed() } };
                // Whole dots, so that no white line is left between two strips.
                let edge = |row: usize| (top + high_px * row as f32 / rows as f32).round() as i32;
                let (y0, y1) = (edge(first), edge(first + count));
                let done = unsafe { StretchDIBits(printer, left.round() as i32, y0, wide_px.round() as i32, y1 - y0, 0, 0, columns as i32, count as i32, strip.as_ptr().cast(), &head, DIB_RGB_COLORS, SRCCOPY) };
                if done == 0 || done == GDI_ERROR {
                    return Err("StretchDIBits");
                }
            }
            if unsafe { EndPage(printer) } <= 0 {
                return Err("EndPage");
            }
            Ok(())
        };
        if let Err(step) = page() {
            unsafe { AbortDoc(printer) };
            return Err(step.into());
        }
        if unsafe { EndDoc(printer) } <= 0 {
            return Err("EndDoc".into());
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::ptr::null_mut;
        use windows_sys::Win32::Graphics::Gdi::CreateDCW;

        /// Prints into a file with the printer that Windows brings along.
        #[test]
        fn a_wide_and_a_high_sheet_are_printed() {
            let printer = unsafe { CreateDCW(wide("WINSPOOL").as_ptr(), wide("Microsoft Print to PDF").as_ptr(), null(), null_mut()) };
            if printer.is_null() {
                eprintln!("skipped: no printer for PDF files");
                return;
            }
            let dir = tempfile::tempdir().unwrap();
            for (w, h) in [(420, 297), (594, 841), (100, 100)] {
                let file = dir.path().join(format!("{w}.pdf"));
                let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}"><rect width="50" height="20" fill="#a03020"/></svg>"##);
                draw(printer, &svg, "Prüfung – שלום", Some(file.to_str().unwrap())).unwrap();
                // The file is written by the spooler, some time later.
                let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
                while !std::fs::read(&file).is_ok_and(|b| b.starts_with(b"%PDF") && b.len() > 500) {
                    assert!(std::time::Instant::now() < end, "{w} × {h}: nothing was printed");
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
            }
            unsafe { DeleteDC(printer) };
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod system {
    /// Shows the PDF; the program for it can print.
    pub fn print(svg: &str, _title: &str) -> Result<bool, String> {
        let path = std::env::temp_dir().join(format!("treecraft-{}.pdf", std::process::id()));
        std::fs::write(&path, crate::render::pdf_from_svg(svg)?).and_then(|()| crate::platform::open_path(&path)).map_err(|e| e.to_string())?;
        Ok(false)
    }
}
