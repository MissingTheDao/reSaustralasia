//! The names in the records of a map. They are the only key to what a record is, so the reader cannot do without them.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Pig,
    Pickup,
    Building,
    Vehicle,
    Scenery,
    Fish,
    /// Two sheep in a map the game never starts. It does not know the name.
    Unknown,
}

const PIGS: &[&str] = &[
    "AC_ME", "CO_ME", "GR_ME", "HV_ME", "LE_ME", "ME_ME", "SA_ME", "SB_ME", "SN_ME", "SP_ME",
];
const PICKUPS: &[&str] = &[
    "CRATE1", "CRATE2", "CRATE4", "DRUM", "DRUM2", "PROPOINT",
];
const BUILDINGS: &[&str] = &[
    "BIG_GUN", "M_TENT1", "M_TENT2", "PILLBOX", "SHELTER", "TENT_S",
];
const VEHICLES: &[&str] = &[
    "AMLAUNCH", "AM_TANK", "CARRY", "TANK",
];
const SCENERY: &[&str] = &[
    "BARBWIR2", "BARBWIRE", "BARREL", "BIGLOONY", "BOG", "BRF01PPP", "BRID2C3", "BRID2_C", "BRID2_C1", "BRID2_S", "BRID2_S2", "BRIDGE_C",
    "BRIDGE_S", "BRIDG_C2", "BRR02PPP", "BRW01PPP", "BRW04_D_", "BRW04_W_", "BRW06DW_", "BRW06_W_", "BUSH1", "BUSH2", "BUSH2H", "BUSH3",
    "CACT2", "CACTUS", "CHIM", "DUMMY", "D_BRID", "FLOWERS", "FLOWERS2", "FLOWERS3", "GATE", "GATES", "GRASS", "GRASS1", "GRASS2",
    "IRONGATE", "LAMP", "LU_B_SU", "M1F01PPP", "M1F02PPP", "M1F03PPP", "M1F05PPP", "M1S_ST01", "M1S_SU02", "M1S_SU03", "M1S_WD01",
    "M1S_WPP", "M1W03PPP", "M1W04PPP", "M1W04_W_", "M1W05PPP", "M1W05_W_", "M1W06DW_", "M1W06PPP", "M1W06_W_", "M1W07PPP", "M1W07PWW",
    "MONO", "MOONS", "PIST", "RADAR", "RADAR1", "RELAX1", "S1S_SU02", "S1S_SU03", "S1S_SU04", "S1W01PPP", "SIGN", "SNOWB", "SNOWH",
    "SNR05PPP", "STF01PPP", "STF02PPP", "STF03PPP", "STF04PPP", "STF05PPP", "STR06PPP", "STS_ST01", "STS_SU02", "STUMP1", "STUMP2",
    "STW04PP2", "STW04PPP", "STW04_D2", "STW04_W2", "STW04_W_", "STW05PPP", "STW05_W_", "STW06DW_", "STW06PPP", "STW06_W_", "STW07PPP",
    "STW07PWW", "SW2ARM", "SWILL2", "TREEB", "TREEBH", "TREEBH1", "TREEG", "TREEGH", "TREEGH1", "TREEGH2", "TREEP", "TREEPA", "TREEPAH",
    "TREEPAH1", "TREEPAH2", "TREEPH", "TREEPH1", "TREEPH2", "TREEW", "TV", "W1R06PPP", "W1W06DW_", "W1W06_W_", "W1W07PWW", "WIND2",
    "WIND2H", "WIND2V", "WINDM", "WIN_SH", "WIN_SV",
];

impl Kind {
    /// By the name in a record. `None` for a name that is in no file of the game.
    pub fn of(name: &str) -> Option<Kind> {
        let lists = [(PIGS, Kind::Pig), (PICKUPS, Kind::Pickup), (BUILDINGS, Kind::Building), (VEHICLES, Kind::Vehicle),
            (SCENERY, Kind::Scenery), (&["FISH"], Kind::Fish), (&["SHEEP1"], Kind::Unknown)];
        lists.iter().find(|(names, _)| names.contains(&name)).map(|&(_, kind)| kind)
    }
}
