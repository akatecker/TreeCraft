use super::*;
use crate::places::parse_csv;
use crate::store::Store;

/// The invented family with the coordinates of its places.
fn demo() -> (Tree, Locations) {
    let store = Store::open_in_memory().unwrap();
    let id = store.import("d", "D", include_bytes!("../../assets/beispiel.ged"), "").unwrap().tree_id;
    for (path, lat, lon) in parse_csv(include_str!("../../assets/beispiel-orte.csv")).unwrap() {
        store.set_location(&path, Some((lat, lon))).unwrap();
    }
    (store.load(id).unwrap(), Locations::new(&store.locations().unwrap()))
}

fn tree_from(gedcom: &str) -> Tree {
    let store = Store::open_in_memory().unwrap();
    let id = store.import("t", "Probe", gedcom.as_bytes(), "").unwrap().tree_id;
    store.load(id).unwrap()
}

fn options() -> Options {
    Options { date: Some((2026, 12, 29)), ..Options::default() }
}

fn root_attr<'a>(svg: &'a str, name: &str) -> &'a str {
    let head = &svg[..svg.find('>').unwrap()];
    let start = head.find(&format!(" {name}=\"")).unwrap() + name.len() + 3;
    &head[start..start + head[start..].find('"').unwrap()]
}

fn attr(element: &str, name: &str) -> Option<f64> {
    let start = element.find(&format!(" {name}=\""))? + name.len() + 3;
    element[start..start + element[start..].find('"')?].parse().ok()
}

/// The points of a path made of M, L and Z only.
fn path_points(element: &str) -> Vec<(f64, f64)> {
    let Some(start) = element.find(" d=\"") else { return Vec::new() };
    let d = &element[start + 4..];
    let d = &d[..d.find('"').unwrap()];
    if d.contains('A') {
        return Vec::new();
    }
    let numbers: Vec<f64> = d.split(|c: char| c == ' ' || c.is_ascii_alphabetic()).filter(|t| !t.is_empty()).map(|t| t.parse().unwrap()).collect();
    assert_eq!(numbers.len() % 2, 0, "{d}");
    numbers.chunks(2).map(|c| (c[0], c[1])).collect()
}

/// Checks that everything in the drawing lies on the sheet, and what the map field clips
/// lies in or near the field (so no picture of it becomes larger than needed).
fn check_bounds(map: &Drawing) {
    let (w, h) = (map.width, map.height);
    let [fx0, fy0, fx1, fy1] = map.field;
    let near = 3.0 + 30.0 * (w * h / (210.0 * 297.0)).sqrt().sqrt();
    let mut groups: Vec<(bool, bool)> = Vec::new();
    let mut in_definition = false;
    let mut checked = 0;
    for element in map.svg.split('<').skip(1) {
        let element = &element[..element.find('>').unwrap_or(element.len())];
        if element.starts_with("clipPath") {
            in_definition = true;
            continue;
        }
        if element.starts_with("/clipPath") {
            in_definition = false;
            continue;
        }
        if element.starts_with("g ") {
            groups.push((element.contains("clip-path"), element.contains("transform=")));
            continue;
        }
        if element.starts_with("/g") {
            groups.pop();
            continue;
        }
        if in_definition || element.starts_with('/') || element.starts_with("svg") {
            continue;
        }
        let clipped = groups.iter().any(|g| g.0);
        if groups.iter().any(|g| g.1) {
            // Turned as a whole (the degrees at the sides): its numbers are not places.
            continue;
        }
        if clipped && element.starts_with("text") {
            // Letters of a name of a land may begin outside the field; they are cut off.
            continue;
        }
        if element.starts_with("text") && !element.contains("transform=") {
            // A line of text ends where it may stand, too.
            let face = match (element.contains("Pinyon"), element.contains("font-weight"), element.contains("font-style")) {
                (true, _, _) => crate::fonts::Face::Script,
                (_, true, true) => crate::fonts::Face::SemiBoldItalic,
                (_, true, false) => crate::fonts::Face::SemiBold,
                (_, false, true) => crate::fonts::Face::Italic,
                _ => crate::fonts::Face::Regular,
            };
            let rest = &map.svg[map.svg.find(element).unwrap() + element.len() + 1..];
            let text = rest[..rest.find("</text>").unwrap()].replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"");
            let size = attr(element, "font-size").unwrap();
            let end = attr(element, "x").unwrap() + render::text_w(&text, face, size / canvas::PT, attr(element, "letter-spacing").unwrap_or(0.0));
            let y = attr(element, "y").unwrap();
            // The degrees and the line at the foot stand in the margin, all else in the field.
            let margin = y < fy0 || y > fy1;
            let limit = if margin { w } else { fx1 };
            assert!(end <= limit + 0.001, "the text {text:?} ends at {end}, outside {limit}");
            assert!(y - size * 0.8 >= if margin { 0.0 } else { fy0 } && y <= h, "the text {text:?} at {y}");
        }
        let mut points = path_points(element);
        if let (Some(x), Some(y)) = (attr(element, "x"), attr(element, "y")) {
            points.push((x, y));
            if let (Some(rw), Some(rh)) = (attr(element, "width"), attr(element, "height")) {
                points.push((x + rw, y + rh));
            }
        }
        if let (Some(x), Some(y), Some(r)) = (attr(element, "cx"), attr(element, "cy"), attr(element, "r")) {
            points.extend([(x - r, y - r), (x + r, y + r)]);
        }
        for (x, y) in points {
            checked += 1;
            if clipped {
                assert!(x >= fx0 - near && x <= fx1 + near && y >= fy0 - near && y <= fy1 + near, "far outside the map field: {x} {y} in <{element}>");
            } else {
                assert!(x >= -0.001 && x <= w + 0.001 && y >= -0.001 && y <= h + 0.001, "outside the sheet: {x} {y} in <{element}>");
            }
        }
    }
    assert!(groups.is_empty());
    assert!(checked > 500, "{checked}");
    // The field lies on the sheet, dots, names and cartouches lie in the field.
    assert!(fx0 > 0.0 && fy0 > 0.0 && fx1 < w && fy1 < h && fx1 - fx0 > w * 0.8 && fy1 - fy0 > h * 0.8);
    let inside = |b: [f64; 4]| b[0] >= fx0 && b[1] >= fy0 && b[2] <= fx1 && b[3] <= fy1;
    for dot in &map.dots {
        assert!(inside([dot.x - dot.r, dot.y - dot.r, dot.x + dot.r, dot.y + dot.r]), "{} at {} {}", dot.name, dot.x, dot.y);
        if let Some((text, b)) = &dot.label {
            assert!(inside(*b), "{text} {b:?}");
        }
    }
    for (name, b) in &map.towns {
        assert!(inside(*b), "{name} {b:?}");
    }
    assert_eq!(map.cartouches.len(), 4);
    for (i, c) in map.cartouches.iter().enumerate() {
        assert!(inside(*c), "{c:?}");
        // They keep clear of each other.
        for d in &map.cartouches[..i] {
            assert!(c[2] <= d[0] || d[2] <= c[0] || c[3] <= d[1] || d[3] <= c[1], "{c:?} {d:?}");
        }
    }
}

fn dot<'a>(map: &'a Drawing, name: &str) -> &'a Dot {
    map.dots.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("no dot for {name}: {:?}", map.dots.iter().map(|d| &d.name).collect::<Vec<_>>()))
}

fn lines(dot: &Dot) -> Vec<(u8, u32)> {
    let mut lines = dot.lines.clone();
    lines.sort();
    lines
}

#[test]
fn the_demo_tree_gives_a_map_at_every_size() {
    let (tree, locations) = demo();
    // Every size on its own thread: the same work in a fraction of the time.
    let (tree, locations) = (&tree, &locations);
    std::thread::scope(|scope| for format in Format::ALL {
        scope.spawn(move || for generations in [2, 4, 6, 10] {
            for orientation in Orientation::ALL {
                let options = Options { generations, format, orientation, ..options() };
                let map = map(tree, locations, "I30", &options).unwrap();
                let (short, long) = format.size();
                let landscape = map.width > map.height;
                match orientation {
                    Orientation::Landscape => assert!(landscape),
                    Orientation::Portrait => assert!(!landscape),
                    Orientation::Auto => {}
                }
                assert_eq!((map.width, map.height), if landscape { (long, short) } else { (short, long) });
                // One unit of the drawing is one millimetre of the paper.
                assert_eq!(root_attr(&map.svg, "width"), format!("{}mm", map.width));
                assert_eq!(root_attr(&map.svg, "height"), format!("{}mm", map.height));
                assert_eq!(root_attr(&map.svg, "viewBox"), format!("0 0 {} {}", map.width, map.height));
                assert!(map.svg.ends_with("</svg>\n"));
                assert!(!map.svg.contains("NaN") && !map.svg.contains("inf"));
                assert!(!map.dots.is_empty() && map.rivers > 0);
                if let (Some(base), Some(roll)) = (format.base(), format.roll()) {
                    // A roll: the page is as wide as the roll and carries the map of the A
                    // format, enlarged, with all of it inside the margin of the plotter.
                    assert_eq!(short, roll.short);
                    let plain = super::map(tree, locations, "I30", &Options { format: base, ..options.clone() }).unwrap();
                    let body = &plain.svg[plain.svg.find('>').unwrap() + 1..plain.svg.rfind("</svg>").unwrap()];
                    assert!(map.svg.contains(body), "the map of {base:?} is the content");
                    let margin = crate::paper::PRINTER_MARGIN_MM;
                    assert!((map.width.min(map.height) - plain.width.min(plain.height) * roll.scale - 2.0 * margin).abs() < 1e-6);
                    assert!(map.width.max(map.height) - plain.width.max(plain.height) * roll.scale >= 2.0 * margin);
                    let (first, plain_first) = (&map.dots[0], &plain.dots[0]);
                    assert!((first.r - plain_first.r * roll.scale).abs() < 1e-9 && first.x > plain_first.x);
                    continue;
                }
                check_bounds(&map);
            }
        });
    });
    // The section of the demo family is wider than high, so the sheet lies.
    let map = map(tree, locations, "I30", &options()).unwrap();
    assert_eq!((map.width, map.height), (594.0, 420.0));
    assert_eq!(svg(tree, locations, "I30", &options()).unwrap(), map.svg);
}

#[test]
fn every_place_with_coordinates_is_a_dot() {
    let (tree, locations) = demo();
    let map = map(&tree, &locations, "I30", &Options { generations: 10, ..options() }).unwrap();
    assert_eq!(map.persons, 19);
    assert_eq!(map.unlocated, 0);
    // The places of the ancestors of I30; known towns carry today's German name
    // (Pressburg is Bratislava, Třebíč is Trebitsch). Every place is a dot, or it is named
    // in the key: Kraków lies too far away for the map, and so does Salzburg by the rule
    // of the module (further than 1.6 times as far from the middle as 85 % of the stays).
    let mut names: Vec<&str> = map.dots.iter().map(|d| d.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["Bratislava", "Brünn", "Graz", "Győr", "Linz", "Steyr", "Trebitsch", "Wien"]);
    assert_eq!(map.far, vec![("Salzburg".to_string(), 2), ("Krakau".to_string(), 1)]);
    assert!(map.svg.contains(">Außerhalb der Karte: Salzburg (2), Krakau (1)<"));
    // With six generations the stays lie closer together and Salzburg is on the map.
    let six = super::map(&tree, &locations, "I30", &options()).unwrap();
    let mut names: Vec<&str> = six.dots.iter().map(|d| d.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["Bratislava", "Graz", "Linz", "Salzburg", "Wien"]);
    assert_eq!(six.far, vec![("Krakau".to_string(), 1)]);
    assert!(six.svg.contains(">Außerhalb der Karte: Krakau (1)<"));
    assert_eq!(dot(&six, "Salzburg").label.as_ref().map(|l| l.0.as_str()), Some("Salzburg"));
    assert_eq!(lines(dot(&six, "Salzburg")), [(4, 1), (5, 1)]);
    // Every dot stands where its coordinates say: west is left, north is up.
    let (wien, linz, graz) = (dot(&map, "Wien"), dot(&map, "Linz"), dot(&map, "Graz"));
    assert!(linz.x < wien.x && graz.y > wien.y && graz.y > linz.y && dot(&map, "Brünn").y < wien.y && dot(&map, "Győr").x > wien.x);
    // Capitals in capitals, regional capitals in semibold, both always; of the other places
    // those with at least two ancestors.
    let label = |name: &str| dot(&map, name).label.as_ref().map(|l| l.0.as_str());
    assert_eq!(label("Wien"), Some("WIEN"));
    assert_eq!(label("Bratislava"), Some("BRATISLAVA"));
    assert_eq!(label("Brünn"), Some("BRÜNN"));
    assert_eq!(label("Graz"), Some("GRAZ"));
    assert_eq!(label("Linz"), Some("Linz"));
    assert_eq!(label("Győr"), Some("Győr"));
    assert_eq!(label("Steyr"), None);
    assert_eq!(label("Trebitsch"), None);
    for name in ["WIEN", "BRATISLAVA", "BRÜNN", "GRAZ", "Linz", "Győr"] {
        assert!(map.svg.contains(&format!(">{name}</text>")), "{name}");
    }
    // A place of the family is not drawn a second time as a town for orientation.
    for d in &map.dots {
        assert!(map.towns.iter().all(|t| t.0 != d.name), "{}", d.name);
    }
    // Towns for orientation: the regional capitals always, smaller towns where there is room.
    let town = |name: &str| map.towns.iter().any(|t| t.0 == name);
    assert!(town("St. Pölten") && town("Eisenstadt"));
    assert!(town("Krems") || town("Melk") || town("Wels"));
    // No name lies on another one.
    let mut boxes: Vec<(&str, [f64; 4])> = map.towns.iter().map(|t| (t.0.as_str(), t.1)).collect();
    boxes.extend(map.dots.iter().filter_map(|d| d.label.as_ref().map(|l| (l.0.as_str(), l.1))));
    for (i, (a, x)) in boxes.iter().enumerate() {
        for (b, y) in &boxes[..i] {
            assert!(x[2] <= y[0] || y[2] <= x[0] || x[3] <= y[1] || y[3] <= x[1], "{a} lies on {b}");
        }
    }
}

#[test]
fn the_area_of_a_dot_follows_the_number_of_ancestors() {
    let (tree, locations) = demo();
    // Two generations: the person (born in Linz), the father (born and married in Linz) and
    // the mother (born in Graz, married in Linz).
    let map2 = map(&tree, &locations, "I30", &Options { generations: 2, format: Format::A4, ..options() }).unwrap();
    assert_eq!(map2.dots.len(), 2);
    assert_eq!((dot(&map2, "Linz").count, dot(&map2, "Graz").count), (3, 1));
    assert_eq!(lines(dot(&map2, "Linz")), [(0, 3)]);
    // On A4 a dot for one ancestor has the radius 0.6 + 0.58 mm, the area grows with the number.
    assert!((dot(&map2, "Graz").r - 1.18).abs() < 1e-9);
    assert!((dot(&map2, "Linz").r - (0.6 + 0.58 * 3f64.sqrt())).abs() < 1e-9);
    assert!(map2.svg.contains(&format!("r=\"{:.3}\"", 0.6 + 0.58 * 3f64.sqrt())));

    for format in [Format::A4, Format::A2, Format::A0] {
        let map = map(&tree, &locations, "I30", &Options { generations: 10, format, ..options() }).unwrap();
        let su = (map.width * map.height / (210.0 * 297.0)).sqrt().sqrt();
        for d in &map.dots {
            assert!(d.count >= 1);
            assert_eq!(d.count, d.lines.iter().map(|l| l.1).sum::<u32>(), "{}", d.name);
            // The radius of the module: min(5.5, 0.6 + 0.58 √n) times the root of the scale.
            assert!((d.r - (0.6 + 0.58 * (d.count as f64).sqrt()).min(5.5) * su).abs() < 1e-9, "{}", d.name);
        }
        for a in &map.dots {
            for b in &map.dots {
                assert_eq!(a.count.cmp(&b.count), a.r.total_cmp(&b.r), "{} {}", a.name, b.name);
            }
        }
        // Most ancestors lived in Vienna and Linz.
        let mut by_count: Vec<&Dot> = map.dots.iter().collect();
        by_count.sort_by(|a, b| b.count.cmp(&a.count));
        let mut top = [by_count[0].name.as_str(), by_count[1].name.as_str()];
        top.sort();
        assert_eq!(top, ["Linz", "Wien"]);
        assert_eq!(dot(&map, "Steyr").count, 1);
    }
}

#[test]
fn the_colours_are_those_of_the_four_grandparent_lines() {
    let (tree, locations) = demo();
    // I17 has all four grandparents: Franz Baumgartner (4), Katharina Dvořák (5),
    // István Nagy (6) and Erzsébet Kovács (7).
    let map = map(&tree, &locations, "I17", &Options { generations: 3, ..options() }).unwrap();
    assert_eq!(map.persons, 7);
    // Vienna: the person and both parents (0), both grandparents of the father's side.
    assert_eq!(lines(dot(&map, "Wien")), [(0, 3), (4, 1), (5, 1)]);
    // Bratislava: the mother was born there, her parents died there.
    assert_eq!(lines(dot(&map, "Bratislava")), [(0, 1), (6, 1), (7, 1)]);
    assert_eq!(lines(dot(&map, "Győr")), [(6, 1), (7, 1)]);
    assert_eq!(lines(dot(&map, "Linz")), [(4, 1)]);
    // The grandparents married in Brünn, the grandmother was born there.
    assert_eq!(lines(dot(&map, "Brünn")), [(4, 1), (5, 1)]);
    // The colours of the module: blue, green, red, yellow for the lines 4 to 7, brown for
    // the person and the parents.
    let colours = [(4, "#3e68a8"), (5, "#568e50"), (6, "#b24238"), (7, "#cc9224"), (0, "#76604a")];
    for (line, colour) in colours {
        assert_eq!(canvas::hex(render::line_color(line)), colour);
        assert!(map.svg.contains(&format!("fill=\"{colour}\"")), "{colour}");
    }
    // A dot with one line is a full circle in its colour (Linz) …
    let linz = dot(&map, "Linz");
    let circle = |d: &Dot, colour: &str| format!("<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{colour}\"/>", short(d.x), short(d.y), short(d.r));
    assert!(map.svg.contains(&circle(linz, "#3e68a8")), "{}", circle(linz, "#3e68a8"));
    // … one with several is a pie that starts at the top and runs clockwise through the
    // lines 4, 5, 6, 7 and at last 0 (Győr: half red, half yellow).
    let gyor = dot(&map, "Győr");
    let start = format!("<path d=\"M{} {}L", short(gyor.x), short(gyor.y));
    let sectors: Vec<&str> = map.svg.lines().filter(|l| l.starts_with(&start)).collect();
    assert_eq!(sectors.len(), 2, "{sectors:?}");
    assert!(sectors[0].contains("#b24238") && sectors[1].contains("#cc9224"));
    // The red half ends at the top and lies on the right: it begins at the bottom.
    assert!(sectors[0].contains(&format!("L{} {}A", short(gyor.x), short(gyor.y + gyor.r))), "{}", sectors[0]);
    assert!(sectors[0].contains(&format!(" 0 0 0 {} {}Z", short(gyor.x), short(gyor.y - gyor.r))), "{}", sectors[0]);
    // The key names the lines after the names at birth of the grandparents.
    for text in [
        "Linie Baumgartner (Großvater väterlicherseits)",
        "Linie Dvořáková (Großmutter väterlicherseits)",
        "Linie Nagy (Großvater mütterlicherseits)",
        "Linie Kovács (Großmutter mütterlicherseits)",
        "Friedrich Baumgartner und Eltern",
        "Vorfahren, die dort lebten",
        "Stadt (Haupt- und Gebietshauptorte immer)",
        "Flüsse, Seen und Küsten: Natural Earth",
        "Gemeine deutsche Meilen (15 auf einen Grad)",
        "Kilometer",
        "Erklärung",
        "Landkarte der Vorfahren",
        "von Friedrich Baumgartner · in 3 Generationen",
        "GEZEICHNET ANNO 2026",
        "Gezeichnet am 29. Dezember 2026 nach den Familiendaten von D",
    ] {
        assert!(map.svg.contains(&format!(">{text}</text>")), "{text}");
    }
    // Without the mother's parents there are no lines 6 and 7 (I30).
    let map = super::map(&tree, &locations, "I30", &options()).unwrap();
    assert!(!map.svg.contains("#b24238") && !map.svg.contains("#cc9224"));
    assert!(map.svg.contains(">Linie Moser (Großmutter väterlicherseits)</text>") && !map.svg.contains("mütterlicherseits"));
}

/// A number as the drawing writes it.
fn short(v: f64) -> String {
    let text = format!("{v:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[test]
fn the_options_of_the_form() {
    let (tree, locations) = demo();
    let standard = map(&tree, &locations, "I30", &options()).unwrap();
    assert_eq!(Options::default().generations, 6);
    assert_eq!((Options::default().format, Options::default().orientation, Options::default().paper, Options::default().towns), (Format::A2, Orientation::Auto, Paper::Parchment, true));
    // The same input gives the same drawing.
    assert_eq!(standard.svg, map(&tree, &locations, "I30", &options()).unwrap().svg);
    // The paper: parchment with stains, or white without.
    assert!(standard.svg.contains("fill=\"#f4e9ce\"") && standard.svg.contains("<ellipse"));
    let white = map(&tree, &locations, "I30", &Options { paper: Paper::White, ..options() }).unwrap();
    assert!(white.svg.contains("fill=\"#ffffff\"") && !white.svg.contains("#f4e9ce") && !white.svg.contains("<ellipse"));
    // Without the smaller towns only capitals and regional capitals stay.
    let few = map(&tree, &locations, "I30", &Options { towns: false, ..options() }).unwrap();
    let has = |m: &Drawing, name: &str| m.towns.iter().any(|t| t.0 == name);
    assert!(has(&standard, "Hallein") && !has(&few, "Hallein"));
    assert!(has(&few, "St. Pölten") && has(&few, "Eisenstadt") && few.towns.len() < standard.towns.len());
    assert_eq!(few.dots.len(), standard.dots.len());
    // Title and subtitle; too long ones are cut.
    let own = Options { title: "  Unsere Ahnen ".into(), subtitle: "x".repeat(400), ..options() };
    let named = map(&tree, &locations, "I30", &own).unwrap();
    assert!(named.svg.contains(">Unsere Ahnen</text>") && !named.svg.contains("Landkarte der Vorfahren"));
    assert!(named.svg.contains(&format!(">{}</text>", "x".repeat(SUBTITLE_MAX))) && !named.svg.contains(&"x".repeat(SUBTITLE_MAX + 1)));
    // Generations outside the choice are brought into it.
    let one = map(&tree, &locations, "I30", &Options { generations: 0, ..options() }).unwrap();
    assert_eq!(one.persons, 3);
    assert!(one.svg.contains("in 2 Generationen"));
    let many = map(&tree, &locations, "I30", &Options { generations: 99, ..options() }).unwrap();
    assert_eq!(many.persons, 19);
    assert!(many.svg.contains("in 10 Generationen"));
    // Text that would break the drawing is written safely.
    let odd = map(&tree, &locations, "I30", &Options { title: "A & B <c>".into(), ..options() }).unwrap();
    assert!(odd.svg.contains(">A &amp; B &lt;c&gt;</text>"));
    crate::render::png_from_svg(&odd.svg, 300).unwrap();
}

#[test]
fn roots_without_ancestors_or_coordinates_and_unknown_roots() {
    let (tree, locations) = demo();
    // Claudia Berger has no parents in the tree: a map of her own places.
    let alone = map(&tree, &locations, "I29", &options()).unwrap();
    assert_eq!(alone.persons, 1);
    let mut names: Vec<&str> = alone.dots.iter().map(|d| d.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["Graz", "Linz"]);
    assert!(alone.svg.contains(">Claudia Berger und Eltern</text>") && !alone.svg.contains(">Linie "));
    check_bounds(&alone);
    // Without any coordinates the module draws its home section (Austria, Bohemia, Moravia
    // and western Hungary) without dots and says in the key how many persons are missing.
    let nowhere = map(&tree, &Locations::default(), "I30", &options()).unwrap();
    assert!(nowhere.dots.is_empty() && nowhere.far.is_empty());
    assert_eq!((nowhere.persons, nowhere.unlocated), (11, 11));
    assert!(nowhere.svg.contains(">11 Personen ohne Ort mit Koordinaten</text>"));
    assert!(nowhere.towns.iter().any(|t| t.0 == "Wien") && nowhere.towns.iter().any(|t| t.0 == "Brünn"));
    check_bounds(&nowhere);
    let single = map(&tree, &Locations::default(), "I29", &options()).unwrap();
    assert!(single.svg.contains(">1 Person ohne Ort mit Koordinaten</text>"));
    // A root that does not exist, or is not a person.
    for root in ["I999", "F1", ""] {
        let error = svg(&tree, &locations, root, &options()).unwrap_err();
        assert!(error.contains("gibt es in diesem Stammbaum nicht"), "{error}");
    }
}

/// An invented family on the Adriatic coast, with coordinates in the GEDCOM lines, a suburb
/// of Trieste, a place overseas and a person without any place.
const COAST: &str = "0 HEAD\n1 CHAR UTF-8\n\
0 @I1@ INDI\n1 NAME Marco /Rossi/\n1 BIRT\n2 DATE 1900\n2 PLAC Triest, Küstenland\n3 MAP\n4 LATI N45.65\n4 LONG E13.777\n1 FAMC @F1@\n\
0 @I2@ INDI\n1 NAME Paolo /Rossi/\n1 BIRT\n2 DATE 1870\n2 PLAC Roiano (Rojan), Küstenland\n3 MAP\n4 LATI N45.672\n4 LONG E13.777\n1 DEAT\n2 DATE 1940\n2 PLAC Buenos Aires, Argentinien\n3 MAP\n4 LATI S34.6\n4 LONG W58.38\n1 FAMS @F1@\n1 FAMC @F2@\n\
0 @I3@ INDI\n1 NAME Lucia /Bianchi/\n1 BIRT\n2 DATE 1875\n2 PLAC Venedig\n3 MAP\n4 LATI N45.438\n4 LONG E12.336\n1 RESI\n2 DATE 1890\n2 PLAC Rovigno, Istrien\n3 MAP\n4 LATI N45.081\n4 LONG E13.639\n1 RESI\n2 PLAC Ohne Datum\n3 MAP\n4 LATI N44.0\n4 LONG E15.0\n1 DEAT\n2 PLAC Triest, Küstenland\n1 FAMS @F1@\n\
0 @I4@ INDI\n1 NAME Ivan /Rossi/\n1 CHR\n2 DATE 1840\n2 PLAC Zadar\n3 MAP\n4 LATI N44.119\n4 LONG E15.231\n1 BIRT\n2 DATE 1840\n2 PLAC Rijeka\n3 MAP\n4 LATI N45.327\n4 LONG E14.442\n1 BURI\n2 PLAC Pula\n3 MAP\n4 LATI N44.87\n4 LONG E13.85\n1 FAMS @F2@\n\
0 @I5@ INDI\n1 NAME Ana /Horvat/\n1 FAMS @F2@\n\
0 @F1@ FAM\n1 HUSB @I2@\n1 WIFE @I3@\n1 CHIL @I1@\n1 MARR\n2 DATE 1898\n2 PLAC Triest, Küstenland\n\
0 @F2@ FAM\n1 HUSB @I4@\n1 WIFE @I5@\n1 CHIL @I2@\n\
0 TRLR\n";

#[test]
fn coordinates_in_the_gedcom_lines_coasts_and_places_far_away() {
    let tree = tree_from(COAST);
    let map = map(&tree, &Locations::default(), "I1", &Options { generations: 3, ..options() }).unwrap();
    assert_eq!((map.persons, map.unlocated), (5, 1));
    assert!(map.svg.contains(">1 Person ohne Ort mit Koordinaten</text>"));
    let mut names: Vec<&str> = map.dots.iter().map(|d| d.name.as_str()).collect();
    names.sort();
    // The birth counts before the baptism, a residence without a date does not count, the
    // burial stands in for the missing death; the place overseas goes into the key.
    assert_eq!(names, ["Pula", "Rijeka", "Rovigno", "Triest", "Venedig"]);
    assert_eq!(map.far, vec![("Buenos Aires".to_string(), 1)]);
    assert!(map.svg.contains(">Außerhalb der Karte: Buenos Aires (1)<"));
    // Roiano lies within the reach of Trieste and becomes part of it (its ancestor is added,
    // as in the module); the marriage in Trieste has no coordinates of its own and takes
    // those written at the birth there.
    let triest = dot(&map, "Triest");
    assert_eq!(triest.count, 4);
    assert_eq!(lines(triest), [(0, 4)]);
    assert_eq!((triest.lon, triest.lat, triest.rank), (13.777, 45.65, 2));
    assert_eq!(lines(dot(&map, "Rijeka")), [(4, 1)]);
    assert_eq!(dot(&map, "Venedig").label.as_ref().map(|l| l.0.as_str()), Some("VENEDIG"));
    // The Adriatic: a sea with coast lines, and the lagoon city lies west of Istria.
    assert!(map.sea);
    assert!(dot(&map, "Venedig").x < dot(&map, "Rovigno").x && dot(&map, "Pula").y > triest.y);
    check_bounds(&map);
    crate::render::png_from_svg(&map.svg, 600).unwrap();
    // A place alone in the world, far from the data of the map: a sheet of sea with its dot.
    let lonely = tree_from("0 HEAD\n0 @I1@ INDI\n1 NAME Juan /Pérez/\n1 BIRT\n2 PLAC Buenos Aires\n3 MAP\n4 LATI S34.6\n4 LONG W58.38\n0 TRLR\n");
    let map = super::map(&lonely, &Locations::default(), "I1", &options()).unwrap();
    assert_eq!(map.dots.len(), 1);
    assert!(map.sea && map.far.is_empty());
    check_bounds(&map);
    // Coordinates that are no coordinates are left out.
    let wrong = tree_from("0 HEAD\n0 @I1@ INDI\n1 NAME A /B/\n1 BIRT\n2 PLAC Irgendwo\n3 MAP\n4 LATI N948.2\n4 LONG E16.3\n0 TRLR\n");
    let map = super::map(&wrong, &Locations::default(), "I1", &options()).unwrap();
    assert!(map.dots.is_empty());
    assert_eq!(map.unlocated, 1);
}

#[test]
fn the_table_of_locations_gives_coordinates_one_level_up_at_most() {
    let store = Store::open_in_memory().unwrap();
    let text = "0 HEAD\n0 @I1@ INDI\n1 NAME A /B/\n1 BIRT\n2 PLAC Kleinmünchen, Linz, Oberösterreich, Österreich\n1 DEAT\n2 PLAC Hof, Dorf, Tal, Oberösterreich, Österreich\n0 TRLR\n";
    let id = store.import("t", "T", text.as_bytes(), "").unwrap().tree_id;
    for (path, lat, lon) in parse_csv(include_str!("../../assets/beispiel-orte.csv")).unwrap() {
        store.set_location(&path, Some((lat, lon))).unwrap();
    }
    let tree = store.load(id).unwrap();
    let map = map(&tree, &Locations::new(&store.locations().unwrap()), "I1", &options()).unwrap();
    // Kleinmünchen is not in the table, Linz one level up is; the farm two levels below the
    // next known place stays without coordinates, as in the module.
    assert_eq!(map.dots.len(), 1);
    assert_eq!(map.dots[0].name, "Linz");
    assert_eq!(map.dots[0].count, 1);
}

#[test]
fn pdf_and_png_can_be_made() {
    let (tree, locations) = demo();
    let svg = svg(&tree, &locations, "I30", &options()).unwrap();
    let pdf = crate::render::pdf_from_svg(&svg).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    // The text stays text, in the fonts of the program.
    let text = String::from_utf8_lossy(&pdf);
    for name in ["EBGaramond-Regular", "EBGaramond-Italic", "EBGaramond-SemiBold", "PinyonScript"] {
        assert!(text.contains(name), "{name} is not in the PDF");
    }
    // One page of the size of the paper (A2 landscape, in points).
    assert!(text.contains("/MediaBox [0 0 1683.77") && text.contains(" 1190.55"), "page size");
    let png = crate::render::png_from_svg(&svg, 2400).unwrap();
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    let picture = image::load_from_memory(&png).unwrap().to_rgb8();
    assert_eq!((picture.width(), picture.height()), (2400, 1697));
    // The sheet is parchment, not empty: there is ink on it and the blue of a line.
    let near = |p: &image::Rgb<u8>, c: [i32; 3]| (0..3).all(|i| (p.0[i] as i32 - c[i]).abs() < 40);
    let paper = picture.pixels().filter(|p| near(p, [244, 233, 206])).count();
    let ink = picture.pixels().filter(|p| near(p, [50, 37, 25])).count();
    let blue = picture.pixels().filter(|p| near(p, [62, 104, 168])).count();
    let total = (picture.width() * picture.height()) as usize;
    assert!(paper > total / 2 && ink > total / 200 && blue > 100, "{paper} {ink} {blue} of {total}");
    if let Some(dir) = std::env::var_os("TREECRAFT_TEST_OUT").map(std::path::PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("oldmap.png"), &png).unwrap();
        std::fs::write(dir.join("oldmap.pdf"), &pdf).unwrap();
        std::fs::write(dir.join("oldmap.svg"), &svg).unwrap();
        // More sheets to look at: all four lines on A3, a small upright sheet on white
        // paper, the whole demo family on A0 and an invented family on the coast.
        let coast = tree_from(COAST);
        let none = Locations::default();
        let sheets: [(&str, &Tree, &Locations, &str, Options); 4] = [
            ("oldmap-linien-a3.png", &tree, &locations, "I17", Options { generations: 4, format: Format::A3, ..options() }),
            ("oldmap-a4-hoch-weiss.png", &tree, &locations, "I30", Options { generations: 5, format: Format::A4, orientation: Orientation::Portrait, paper: Paper::White, ..options() }),
            ("oldmap-a0.png", &tree, &locations, "I30", Options { generations: 10, format: Format::A0, ..options() }),
            ("oldmap-kueste-a3.png", &coast, &none, "I1", Options { generations: 3, format: Format::A3, ..options() }),
        ];
        for (file, tree, locations, root, options) in sheets {
            let svg = super::svg(tree, locations, root, &options).unwrap();
            std::fs::write(dir.join(file), crate::render::png_from_svg(&svg, 3000).unwrap()).unwrap();
        }
    }
}

/// Real data as a test of robustness. Nothing of it is printed or written anywhere; only
/// technical properties are checked.
#[test]
fn a_real_file_does_not_break_the_map() {
    let Some(path) = crate::testdata::real_files().into_iter().next() else { return };
    let Ok(bytes) = std::fs::read(path) else { return };
    let store = Store::open_in_memory().unwrap();
    let Ok(report) = store.import("r", "R", &bytes, "") else { panic!("the file cannot be imported") };
    let tree = store.load(report.tree_id).unwrap();
    let persons: Vec<String> = tree.of_type(crate::model::RecordType::Individual).map(|r| r.xref().to_string()).collect();
    assert!(!persons.is_empty());
    let step = (persons.len() / 20).max(1);
    let mut drawn = 0;
    for (i, root) in persons.iter().step_by(step).enumerate() {
        let options = Options { generations: 5, format: Format::ALL[i % 5], orientation: Orientation::ALL[i % 3], ..options() };
        // Only the coordinates the file itself has: an empty table of locations.
        let Ok(map) = map(&tree, &Locations::default(), root, &options) else { panic!("person number {i} gives an error") };
        assert!(map.svg.starts_with("<svg") && map.svg.ends_with("</svg>\n"), "person number {i}");
        assert!(!map.svg.contains("NaN"), "person number {i}");
        assert!(map.persons >= 1 && map.unlocated <= map.persons, "person number {i}");
        assert!(map.dots.iter().all(|d| d.x.is_finite() && d.y.is_finite() && d.r > 0.0), "person number {i}");
        drawn += 1;
    }
    assert!(drawn >= 20.min(persons.len()));
    // A second round with invented coordinates (in the memory of the test only), so the dots,
    // names and sections are tried with the shape of real data: every place of the file is
    // put somewhere between the Alps and the Baltic Sea by its number, some far away.
    let mut seed = 4711u64;
    let mut next = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as f64 / (1u64 << 31) as f64
    };
    for (i, place) in crate::places::places(&tree).iter().enumerate() {
        let (lat, lon) = if i % 37 == 36 { (next() * 150.0 - 70.0, next() * 340.0 - 170.0) } else { (44.0 + next() * 10.0, 8.0 + next() * 16.0) };
        store.set_location(&place.path, Some((lat, lon))).unwrap();
    }
    let locations = Locations::new(&store.locations().unwrap());
    let mut dots = 0;
    for (i, root) in persons.iter().step_by(step).enumerate() {
        let options = Options { generations: 5, format: Format::ALL[(i + 2) % 5], orientation: Orientation::ALL[(i + 1) % 3], ..options() };
        let Ok(map) = map(&tree, &locations, root, &options) else { panic!("person number {i} gives an error with coordinates") };
        assert!(map.svg.ends_with("</svg>\n") && !map.svg.contains("NaN"), "person number {i}");
        let [x0, y0, x1, y1] = map.field;
        assert!(map.dots.iter().all(|d| d.r > 0.0 && d.x - d.r >= x0 && d.x + d.r <= x1 && d.y - d.r >= y0 && d.y + d.r <= y1), "person number {i}");
        assert!(map.dots.iter().all(|d| d.count >= 1 && d.count == d.lines.iter().map(|l| l.1).sum::<u32>()), "person number {i}");
        assert!(map.unlocated <= map.persons, "person number {i}");
        dots += map.dots.len();
    }
    assert!(dots > 0);
    assert!(svg(&tree, &Locations::default(), "@@nobody@@", &options()).is_err());
}

/// The letters of the names that follow a line: x, y, angle and size of each, by name.
fn bent_names(svg: &str) -> Vec<(String, Vec<(f64, f64, f64, f64)>)> {
    let mut out: Vec<(String, Vec<(f64, f64, f64, f64)>)> = Vec::new();
    let mut open = false;
    for piece in svg.split('<').skip(1).filter(|p| !p.starts_with("/text")) {
        let (head, text) = piece.split_once('>').unwrap_or((piece, ""));
        let text = text.trim_end_matches('\n');
        if !(head.starts_with("text") && text.chars().count() == 1 && head.contains("font-style=\"italic\"")) {
            open = false;
            continue;
        }
        let turn = head.split_once("rotate(").map_or(0.0, |r| r.1.split(' ').next().unwrap().parse::<f64>().unwrap());
        let letter = (attr(head, "x").unwrap(), attr(head, "y").unwrap(), turn.to_radians(), attr(head, "font-size").unwrap());
        // A new name begins with another size or far away.
        if open && out.last().is_some_and(|(_, l)| l.last().is_some_and(|p| p.3 == letter.3 && (p.0 - letter.0).hypot(p.1 - letter.1) < letter.3 * 2.2)) {
            let last = out.last_mut().unwrap();
            last.0.push_str(text);
            last.1.push(letter);
        } else {
            out.push((text.to_string(), vec![letter]));
        }
        open = true;
    }
    out
}

#[test]
fn names_along_a_bend_have_even_gaps() {
    let (tree, locations) = demo();
    let mut names = 0;
    let mut carpathians = false;
    for lang in [crate::i18n::Lang::De, crate::i18n::Lang::En] {
        crate::i18n::set_lang_here(Some(lang));
        for format in [Format::A4, Format::A2, Format::A0] {
            let map = map(&tree, &locations, "I30", &Options { format, ..options() }).unwrap();
            for (name, letters) in bent_names(&map.svg) {
                if name.chars().count() < 4 {
                    continue;
                }
                names += 1;
                carpathians |= name == "KARPATEN" || name == "CARPATHIANS";
                // The blank between two words is not drawn: that gap does not count.
                let blank = ["Kleine|Donau", "Little|Danube", "BOHEMIAN|FOREST"].iter().find(|n| n.replace('|', "") == name).and_then(|n| n.find('|'));
                let gaps: Vec<f64> = letters.windows(2).zip(name.chars()).enumerate().filter(|(i, _)| Some(i + 1) != blank).map(|(_, (pair, c))| {
                    let (a, b) = (pair[0], pair[1]);
                    let wide = render::text_w(&c.to_string(), crate::fonts::Face::Italic, a.3 / canvas::PT, 0.0);
                    // From the middle of the end of one letter to the start of the next, at half
                    // the height of the letters.
                    let up = a.3 * 0.33;
                    let end = (a.0 + a.2.cos() * wide + a.2.sin() * up, a.1 + a.2.sin() * wide - a.2.cos() * up);
                    let start = (b.0 + b.2.sin() * up, b.1 - b.2.cos() * up);
                    ((start.0 - end.0) * a.2.cos() + (start.1 - end.1) * a.2.sin()) / a.3
                }).collect();
                let (low, high) = gaps.iter().fold((f64::MAX, f64::MIN), |(l, h), g| (l.min(*g), h.max(*g)));
                assert!(high - low < 0.15 && low > 0.0, "{lang:?} {format:?} {name}: {gaps:.2?}");
            }
        }
    }
    crate::i18n::set_lang_here(None);
    assert!(names > 5 && carpathians, "{names}");
}
