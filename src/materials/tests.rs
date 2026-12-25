use super::*;

#[test]
fn every_figure_lies_in_its_spread_and_names_its_source() {
    for m in MATERIALS {
        assert!(
            sheets::SHEETS.iter().any(|s| s.name == m.name),
            "{}",
            m.name
        );
        let c = card(m);
        assert!(KINDS.contains(&m.kind));
        assert_eq!(c.printable, m.made.contains("FDM"));
        for k in KEYS {
            let Some(f) = c.figures.get(k.key) else {
                assert!(!k.needed, "{} {}", m.name, k.key);
                continue;
            };
            assert!(!f.source.is_empty(), "{} {}", m.name, k.key);
            assert!(
                f.value >= k.min
                    && f.value <= k.max
                    && f.low.is_none_or(|l| l <= f.value)
                    && f.high.is_none_or(|h| h >= f.value),
                "{} {} {f:?}",
                m.name,
                k.key
            );
        }
    }
    for s in sheets::SHEETS {
        assert!(MATERIALS.iter().any(|m| m.name == s.name), "{}", s.name);
        for r in s.ranges {
            assert!(KEYS.iter().any(|k| k.key == r.key));
            assert!(!format!("{}{}", s.note, r.source).contains(['—', '–']));
        }
    }
    // No two answer to one name.
    let mut names: Vec<String> = (MATERIALS.iter())
        .flat_map(|m| {
            m.also
                .iter()
                .map(|a| a.to_string())
                .chain([m.name.to_lowercase()])
        })
        .collect();
    names.sort();
    for w in names.windows(2) {
        assert!(
            w[0] != w[1]
                || card(engineering::material(&w[0]).unwrap())
                    .name
                    .to_lowercase()
                    == w[0],
            "{}",
            w[0]
        );
    }
}

#[test]
fn what_the_printer_weighs_is_what_the_library_weighs() {
    for p in crate::print::MATERIALS {
        let m = engineering::material(p.name).unwrap_or_else(|| panic!("{}", p.name));
        assert!(
            (m.density / p.density - 1.0).abs() < 0.011,
            "{}: {} and {}",
            p.name,
            m.density,
            p.density
        );
    }
}

#[test]
fn a_need_in_plain_words_finds_the_ones_that_meet_it() {
    let f = find("light, holds 80 C, printable");
    assert_eq!(f.taken, ["light, best first", "holds 80 °C", "printable"]);
    let names: Vec<_> = f.fits.iter().map(|p| p.name.as_str()).collect();
    for n in ["ABS", "ASA", "PC filament", "PA6-CF"] {
        assert!(names.contains(&n), "{names:?}");
    }
    assert!(!names.contains(&"PLA") && !names.contains(&"PETG") && !names.contains(&"PEEK"));
    // Lightest first, and one nobody gave a temperature for is set apart.
    assert_eq!(names[0], "ABS");
    assert!(
        f.unsure
            .iter()
            .any(|p| p.name == "TPU 95A" && p.why.iter().any(|w| w.contains("no figure")))
    );
    // The same in Fahrenheit, and with a number that has a comma in it.
    assert_eq!(find("holds 176 F").taken, ["holds 80 °C"]);
    let f = find("strength 1,000 MPa and metal");
    assert_eq!(f.taken, ["strength of 1000 MPa or more", "a metal"]);
    assert!(
        f.fits.iter().all(
            |p| ["17-4PH H900 stainless steel", "Inconel 718 nickel alloy"]
                .contains(&p.name.as_str())
        ) && f.fits.len() == 2,
        "{f:?}"
    );
    // What says nothing is told, and nothing is made of it.
    let f = find("waterproof");
    assert!(f.fits.is_empty() && f.lost == ["waterproof"]);
    assert!(find("  ").taken.is_empty());
    assert_eq!(
        find("under $20 per kg").taken,
        ["price of 20 USD/kg or less"]
    );
}

#[test]
fn a_persons_own_is_kept_checked_and_used() {
    let dir = std::env::temp_dir().join(format!("tessel-stuff-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let save = |c: &Card, was: &str| {
        call("materials_save", &json!({"material": c, "was": was}), &dir)
            .map(|v| serde_json::from_value::<Card>(v).unwrap())
    };
    // The built-in ones stay as they are.
    let pla = sheet("PLA").unwrap();
    assert!(
        save(&pla, "PLA")
            .unwrap_err()
            .contains("already in the library")
    );
    let mut mine = pla.clone();
    (mine.name, mine.base) = ("  Shed   PLA ".into(), "PLA".into());
    mine.figures.get_mut("yield_mpa").unwrap().value = 31.0;
    let kept = save(&mine, "").unwrap();
    assert_eq!(kept.name, "Shed PLA");
    // The changed figure is the person's; the others keep their source.
    assert_eq!(kept.figures["yield_mpa"].source, OWN_SOURCE);
    assert_eq!(kept.figures["yield_mpa"].low, None);
    assert_eq!(kept.figures["density"], pla.figures["density"]);
    let s = crate::stress::material("shed pla").unwrap();
    assert_eq!((s.strength_mpa, s.across_layers), (31.0, 0.6));
    let m = crate::script::build_simple(r#"part("a", box(1, 1, 1)); made_of("a", "Shed PLA");"#)
        .unwrap();
    assert_eq!(m.parts[0].material, "Shed PLA");
    // Once more under that name is another, and changing it counts.
    assert!(save(&mine, "").unwrap_err().contains("already have"));
    let was = changes();
    mine.figures.get_mut("density").unwrap().value = 1.3;
    save(&mine, "Shed PLA").unwrap();
    assert!(changes() > was);
    // Only a test that used it is out of date.
    let used = json!([{"material": "shed pla"}, null]);
    assert!(!stands(was, changes(), &used));
    assert!(stands(
        was,
        changes(),
        &json!(["PETG", {"material": "PLA"}])
    ));
    assert!(stands(changes(), changes(), &used));
    for (key, value, says) in [
        ("density", -1.0, "goes from"),
        ("ultimate_mpa", 10.0, "cannot tear"),
    ] {
        let mut bad = mine.clone();
        bad.figures.get_mut(key).unwrap().value = value;
        assert!(save(&bad, "Shed PLA").unwrap_err().contains(says));
    }
    let mut bad = mine.clone();
    bad.figures.remove("e_gpa");
    assert!(save(&bad, "Shed PLA").unwrap_err().contains("is needed"));
    // Gone from here, it comes back from the file.
    forget("Shed PLA").unwrap();
    assert!(engineering::material("Shed PLA").is_none());
    load(&dir);
    assert_eq!(engineering::material("Shed PLA").unwrap().density, 1.3);
    call("materials_delete", &json!({"name": "Shed PLA"}), &dir).unwrap();
    assert!(engineering::material("Shed PLA").is_none());
    assert!(call("materials_delete", &json!({"name": "PLA"}), &dir).is_err());
    // A file nobody can read is put aside, not written over.
    std::fs::write(dir.join(FILE), "{").unwrap();
    load(&dir);
    assert!(dir.join("materials-unreadable.json").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_is_not_the_same_every_way_is_not_tested() {
    for n in ["oak", "plywood", "carbon fibre", "tpu"] {
        assert!(crate::stress::material(n).is_none(), "{n}");
        let why = engineering::material(n).unwrap().unfit.unwrap();
        let told = crate::stressdata::stuff(n).err().unwrap();
        assert!(told.contains(why), "{told}");
    }
    assert!(!crate::stressdata::materials().contains(&"MDF"));
}
