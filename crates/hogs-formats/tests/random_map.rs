use hogs_formats::random_map::{read_random_map, Interior};

const TEXT: &str = "* name *\nTEXTURES:\nTOTAL 80\n+2:JOINS 1,\nMINE_TEXTURES 64\nTEXTINFO: words\n+0:5 =stone\n+1:1 =grass\n+2:4 =water\n\
    FEATURES 0\nINTERIOR 1 (words)\n+2:TRIES 8, TARGET 0, SPREAD 80, (words) WIGGLY 5, (words)\nOBJECTS:\nSMALL 2\n+BUSH1/\nLARGE 1\n+TANK/\nEND:";

#[test]
fn reads_all_of_it() {
    let map = read_random_map(TEXT.as_bytes()).unwrap();
    assert_eq!((map.texture_count, map.mine_textures), (80, 64));
    assert_eq!(map.grounds.iter().map(|g| g.kind).collect::<Vec<_>>(), [5, 1, 4]);
    assert_eq!(map.grounds[2].joins, Some(1));
    assert_eq!(map.grounds[2].interior, Some(Interior { tries: 8, target: 0, spread: 80, wiggly: 5 }));
    assert_eq!(map.small_objects, ["BUSH1", "TANK"], "counts on into the large ones");
    assert_eq!(map.large_objects, ["TANK"]);
}

#[test]
fn refuses_what_it_does_not_know() {
    assert!(read_random_map(b"").is_err());
    for (old, new) in [("END:", ""), ("TOTAL", "TOTALS"), ("+1:1", "+3:1"), ("INTERIOR 1", "INTERIOR 2"), ("LARGE 1", "LARGE 2"), ("+2:JOINS", "+7:JOINS"), ("+TANK/", "+TANK")] {
        assert!(read_random_map(TEXT.replace(old, new).as_bytes()).is_err(), "{old} -> {new}");
    }
}
