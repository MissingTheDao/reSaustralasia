//! Reads every file of an installed game. `HOGS_DATA` names its folder; without it these tests fail, because a test that looks at nothing
//! must not pass.

use hogs_formats::archive::Archive;
use hogs_formats::bitmap::Bitmap;
use hogs_formats::font::read_font;
use hogs_formats::ground::Ground;
use hogs_formats::model::{read_models, read_skeleton, Model};
use hogs_formats::movement::read_movements;
use hogs_formats::objects::{read_objects, Kind, Object, Order};
use hogs_formats::packed::unpack;
use hogs_formats::random_map::read_random_map;
use hogs_formats::sounds::read_sound_list;
use hogs_formats::texts::read_texts;
use hogs_formats::texture::{read_ground_textures, Texture};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::OnceLock;

const MAPS: usize = 61;

/// All files by their path in capitals: the game does not care how names are written.
fn files() -> &'static BTreeMap<String, Vec<u8>> {
    static FILES: OnceLock<BTreeMap<String, Vec<u8>>> = OnceLock::new();
    FILES.get_or_init(|| {
        let root = std::env::var("HOGS_DATA").expect("HOGS_DATA has to name the folder of an installed game");
        let mut files = BTreeMap::new();
        collect(Path::new(&root), "", &mut files);
        assert!(!files.is_empty(), "no files in {root}");
        files
    })
}

fn collect(folder: &Path, name: &str, files: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let name = format!("{name}{}", entry.file_name().to_str().unwrap().to_uppercase());
        if entry.file_type().unwrap().is_dir() {
            collect(&entry.path(), &format!("{name}/"), files);
        } else {
            // Sounds and films are only looked up here.
            let content = if name.ends_with(".WAV") || name.ends_with(".BIK") || name.ends_with(".OGG") { Vec::new() } else { std::fs::read(entry.path()).unwrap() };
            files.insert(name, content);
        }
    }
}

fn with_ending(ending: &str) -> Vec<(&'static str, &'static [u8])> {
    files().iter().filter(|(name, _)| name.ends_with(ending)).map(|(name, bytes)| (name.as_str(), bytes.as_slice())).collect()
}

fn file(name: &str) -> &'static [u8] {
    files().get(name).unwrap_or_else(|| panic!("{name} is missing"))
}

/// The value, or a failure that names the file.
fn ok<T>(name: &str, result: hogs_formats::Result<T>) -> T {
    result.unwrap_or_else(|e| panic!("{name}: {e}"))
}

struct Map {
    name: &'static str,
    objects: Vec<Object>,
    ground: Ground,
    ground_textures: usize,
    models: Vec<Model>,
    model_textures: usize,
}

impl Map {
    fn is_random(&self) -> bool {
        self.name.starts_with("GEN")
    }
}

fn maps() -> &'static [Map] {
    static READ: OnceLock<Vec<Map>> = OnceLock::new();
    READ.get_or_init(|| {
        let names = with_ending(".POG").into_iter().map(|(path, _)| path.strip_prefix("MAPS/").unwrap().strip_suffix(".POG").unwrap());
        let maps: Vec<Map> = names.map(|name| {
            let path = |ending: &str| format!("MAPS/{name}.{ending}");
            let models = ok(name, Archive::read(file(&path("MAD"))));
            let textures = ok(name, Archive::read(file(&path("MTD"))));
            for texture in &textures.files {
                ok(&format!("{name}/{}", texture.name), Texture::read(texture.bytes));
            }
            Map {
                name,
                objects: ok(name, read_objects(file(&path("POG")))),
                ground: ok(name, Ground::read(file(&path("PMG")), 16)),
                ground_textures: ok(name, read_ground_textures(file(&path("PTG")))).len(),
                models: ok(name, read_models(&models)),
                model_textures: textures.files.len(),
            }
        }).collect();
        assert_eq!(maps.len(), MAPS);
        maps
    })
}

#[test]
fn every_map_is_read_to_the_end() {
    assert_eq!(maps().iter().map(|m| m.objects.len()).sum::<usize>(), 6322);
    for map in maps() {
        assert_eq!(map.ground.blocks.len(), 256, "{}", map.name);
    }
}

#[test]
fn everything_placed_has_a_model() {
    for map in maps() {
        let models: BTreeSet<_> = map.models.iter().map(|m| m.name.to_uppercase()).collect();
        for object in map.objects.iter().filter(|o| matches!(o.kind, Kind::Scenery | Kind::Building | Kind::Vehicle | Kind::Pickup)) {
            // The propaganda points are drawn from a file of their own.
            assert!(models.contains(&object.name) || object.name == "PROPOINT", "{}: {}", map.name, object.name);
        }
    }
}

#[test]
fn only_a_map_that_is_never_started_has_an_unknown_name() {
    let maps: BTreeSet<_> = maps().iter().filter(|m| m.objects.iter().any(|o| o.kind == Kind::Unknown)).map(|m| m.name).collect();
    assert_eq!(maps, BTreeSet::from(["EASY"]));
}

#[test]
fn every_known_order_is_used() {
    let used: BTreeSet<_> = maps().iter().flat_map(|m| &m.objects).map(|o| o.order.code).collect();
    assert_eq!(used, Order::CODES.iter().copied().collect(), "a code nobody uses does not belong into the list");
}

#[test]
fn textures_of_ground_and_models_exist() {
    for map in maps() {
        for model in &map.models {
            let textures = model.triangles.iter().map(|t| t.texture).chain(model.quads.iter().map(|q| q.texture));
            for texture in textures {
                assert!(texture < map.model_textures, "{}: {} wants texture {texture} of {}", map.name, model.name, map.model_textures);
            }
        }
        // The ground of a random map is made anew, what its file holds is never used.
        let largest = map.ground.blocks.iter().flat_map(|b| b.tiles).map(|t| usize::from(t.texture)).max().unwrap();
        assert!(map.is_random() || largest < map.ground_textures, "{}: texture {largest} of {}", map.name, map.ground_textures);
    }
}

#[test]
fn common_corners_of_blocks_agree() {
    let mut different = BTreeMap::new();
    for map in maps() {
        let block = |column: usize, row: usize| &map.ground.blocks[16 * row + column];
        for row in 0..16 {
            for column in 0..15 {
                for i in 0..5 {
                    if block(column, row).corners[5 * i + 4].height != block(column + 1, row).corners[5 * i].height {
                        *different.entry(map.name).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    assert_eq!(different, BTreeMap::new());
}

#[test]
fn random_maps_are_complete() {
    let random = with_ending(".GEN");
    assert_eq!(random.len(), 6);
    for (path, bytes) in random {
        let map = ok(path, read_random_map(bytes));
        let textures = ok(path, read_ground_textures(file(&path.replace(".GEN", ".PTG"))));
        assert_eq!(map.texture_count as usize, textures.len(), "{path}");
        assert!(map.grounds.len() >= 4 && map.mine_textures < map.texture_count, "{path}: {map:?}");
        let models: BTreeSet<_> = maps().iter().find(|m| path.contains(m.name)).unwrap().models.iter().map(|m| m.name.to_uppercase()).collect();
        for name in map.small_objects.iter().chain(&map.large_objects) {
            assert!(Kind::of(name).is_some() && models.contains(name), "{path}: {name}");
        }
    }
}

/// The readers have to notice a value that no file of the game has. Each change is one byte in a file that is read without fault.
#[test]
fn planted_errors_are_found() {
    let broken = |path: &str, at: usize, value: u8| {
        let mut bytes = file(path).to_vec();
        assert_ne!(bytes[at], value);
        bytes[at] = value;
        bytes
    };
    let second = 2 + 94;
    for (what, at, value) in [("name", 0, b'Q'), ("second name", 16, b'Q'), ("number", 38, 9), ("tilt", 40, 1), ("shape", 54, 7), ("seen", 58, 0xff),
        ("side", 59, 3), ("order", 60, 5), ("filling", 70, 1), ("flags", 88, 2), ("pig number", 90, 31)] {
        assert!(read_objects(&broken("MAPS/CAMP.POG", second + at, value)).is_err(), "{what}");
    }
    for (what, at, value) in [("place", 0, 1), ("corner", 11, 1), ("filling", 112, 1), ("kind", 118, 12), ("upper", 119, 9), ("turn", 122, 8)] {
        assert!(Ground::read(&broken("MAPS/CAMP.PMG", at, value), 16).is_err(), "{what}");
    }
    assert!(read_ground_textures(&broken("MAPS/CAMP.PTG", 0, 1)).is_err(), "count of textures");
    assert!(read_movements(&broken("CHARS/MCAP.MAD", 4, 0)).is_err(), "length of a movement");
    assert!(read_skeleton(&broken("CHARS/PIG.HIR", 40, 14)).is_err(), "bone");
    assert!(read_font(&broken("FETEXT/BIG.TAB", 0, 1)).is_err(), "font");
    let archive = Archive::read(file("MAPS/CAMP.MAD")).unwrap();
    let mut faces = archive.files[2].bytes.to_vec();
    faces[24 + 8] = 0xff; // the first model has no triangles, its first quad begins at 24
    assert!(Model::read("", archive.files[0].bytes, archive.files[1].bytes, &faces).is_err(), "corner of a face");
    for path in ["MAPS/CAMP.POG", "MAPS/CAMP.PMG", "MAPS/CAMP.PTG", "MAPS/CAMP.MAD", "CHARS/MCAP.MAD", "CHARS/PIG.HIR", "FETEXT/BIG.TAB"] {
        let bytes = file(path);
        for bytes in [&[][..], &bytes[..bytes.len() - 1], &[bytes, &[1]].concat()] {
            let read = match path.rsplit_once('.').unwrap().1 {
                "POG" => read_objects(bytes).is_ok(),
                "PMG" => Ground::read(bytes, 16).is_ok(),
                "PTG" => read_ground_textures(bytes).is_ok(),
                "HIR" => read_skeleton(bytes).is_ok(),
                "TAB" => read_font(bytes).is_ok(),
                _ if path.contains("MCAP") => read_movements(bytes).is_ok(),
                _ => Archive::read(bytes).is_ok(),
            };
            assert!(!read, "{path} with {} bytes", bytes.len());
        }
    }
}

#[test]
fn skies() {
    let skies: Vec<_> = with_ending(".PMG").into_iter().filter(|(path, _)| path.starts_with("SKYS/")).collect();
    assert_eq!(skies.len(), 39);
    for (path, bytes) in skies {
        let sky = ok(path, Ground::read(bytes, 4));
        let textures = ok(path, read_ground_textures(file(&path.replace(".PMG", ".PTG")))).len();
        assert!(sky.blocks.iter().flat_map(|b| b.tiles).all(|t| usize::from(t.texture) < textures), "{path}");
    }
}

#[test]
fn pigs() {
    let models = ok("pigs", read_models(&ok("pigs", Archive::read(file("CHARS/BRITISH.MAD")))));
    assert_eq!(models.len() % 3, 0, "three levels of detail for each pig");
    let bones: BTreeSet<_> = models.iter().flat_map(|m| &m.corners).map(|c| c.bone).collect();
    assert_eq!(bones, (0..15).collect());
    ok("skeleton", read_skeleton(file("CHARS/PIG.HIR")));
    let movements = ok("movements", read_movements(file("CHARS/MCAP.MAD")));
    assert_eq!(movements.len(), 93);
}

#[test]
fn every_archive_is_read_to_the_end() {
    let mut endings: BTreeMap<String, usize> = BTreeMap::new();
    for (path, bytes) in with_ending(".MAD").into_iter().chain(with_ending(".MTD")).filter(|(path, _)| *path != "CHARS/MCAP.MAD") {
        let archive = ok(path, Archive::read(bytes));
        for f in &archive.files {
            let name = format!("{path}/{}", f.name);
            let ending = f.name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_uppercase());
            match ending.as_str() {
                "TIM" => drop(ok(&name, Texture::read(f.bytes))),
                "BMP" => drop(ok(&name, Bitmap::read(f.bytes))),
                "MGL" | "MGL1" => drop(ok(&name, unpack(f.bytes).and_then(|b| Bitmap::read(&b)))),
                "VTX" | "NO2" | "FAC" => {}
                _ => panic!("{name}: unknown kind of file"),
            }
            *endings.entry(ending).or_default() += 1;
        }
        if archive.files.iter().any(|f| f.name.to_uppercase().ends_with(".FAC")) {
            ok(path, read_models(&archive));
        }
    }
    let expected = [("BMP", 68), ("FAC", 2736), ("MGL", 227), ("MGL1", 10), ("NO2", 2736), ("TIM", 9329), ("VTX", 2736)];
    assert_eq!(endings, expected.map(|(e, n)| (e.to_string(), n)).into());
}

#[test]
fn pictures_and_fonts() {
    let pictures = with_ending(".BMP");
    assert_eq!(pictures.len(), 148);
    for (path, bytes) in pictures {
        ok(path, Bitmap::read(bytes));
    }
    let textures = with_ending(".TIM");
    assert_eq!(textures.len(), 9);
    for (path, bytes) in textures {
        ok(path, Texture::read(bytes));
    }
    let fonts = with_ending(".TAB");
    assert_eq!(fonts.len(), 6);
    for (path, bytes) in fonts {
        ok(path, read_font(bytes));
    }
}

#[test]
fn sounds_exist() {
    let lists = with_ending(".SRL");
    assert_eq!(lists.len(), 3);
    for (path, bytes) in lists {
        for sound in ok(path, read_sound_list(bytes)) {
            assert!(files().contains_key(&sound.to_uppercase()), "{path}: {sound}");
        }
    }
}

#[test]
fn texts() {
    for (name, count) in [("FETEXT", 786), ("GTEXT", 272)] {
        let read = read_texts(file(&format!("LANGUAGE/TEXT/{name}.OFS")), file(&format!("LANGUAGE/TEXT/{name}.BIN")));
        assert_eq!(ok(name, read).len(), count);
    }
}

/// Whatever the game brings that no reader above knows has to be on this list.
#[test]
fn no_file_is_overlooked() {
    let read = ["POG", "PMG", "PTG", "MAD", "MTD", "GEN", "HIR", "BMP", "TIM", "TAB", "SRL", "OFS", "BIN"];
    let other_crates = ["WAV", "OGG", "BIK"];
    let not_needed = ["DLL", "EXE", "TXT", "ICO", "INI", "PDF", "LNK", "INFO", "SDB", "LST", "COM", "PIF", "SP", "ID", "DAT", "MSG", "ZIP", "D3D"];
    for name in files().keys() {
        let ending = name.rsplit_once('.').map_or("", |(_, e)| e);
        assert!([&read[..], &other_crates, &not_needed].iter().any(|list| list.contains(&ending)), "{name}");
    }
}
