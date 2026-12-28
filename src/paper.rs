//! Paper for the large reports: sheets cut from the rolls of a plotter.

/// What an Epson large-format printer (SureColor T and P series) leaves blank at each edge
/// of a roll with its standard setting.
pub const ROLL_MARGIN_MM: f64 = 3.0;

/// The widths of the rolls offered: 36 and 24 inches.
pub const ROLL_WIDE_MM: f64 = 914.0;
pub const ROLL_NARROW_MM: f64 = 610.0;

/// The largest drawing a roll of this width takes, short and long side in mm: across the
/// roll everything between the margins, along it as much as the proportion of the A series
/// (1 : √2) asks for, for which the drawings are made. Printed at 100 % it fills the roll.
pub fn roll_sheet(roll_width_mm: f64) -> (f64, f64) {
    let short = roll_width_mm - 2.0 * ROLL_MARGIN_MM;
    (short, (short * std::f64::consts::SQRT_2).round())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolls_are_used_up_to_the_margin() {
        assert_eq!(roll_sheet(ROLL_WIDE_MM), (908.0, 1284.0));
        assert_eq!(roll_sheet(ROLL_NARROW_MM), (604.0, 854.0));
    }
}
