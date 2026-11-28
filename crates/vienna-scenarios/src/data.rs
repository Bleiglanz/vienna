//! Appendix A tables. Values marked ◇ in the spec are the calibration knobs.

use vrp_domain::{JobKind, LoadVector, Profile, TimeWindow, Vehicle};

pub const SHIFT: TimeWindow = TimeWindow {
    start: 5 * 3600 + 1800,
    end: 15 * 3600 + 1800,
};
pub const DEMAND_SEED: u64 = 20_261_128;

#[derive(Debug)]
pub struct DepotRow {
    pub id: &'static str,
    pub name: &'static str,
    pub lat: f64,
    pub lon: f64,
}

pub const DEPOTS: [DepotRow; 2] = [
    DepotRow {
        id: "D-OTK",
        name: "Ottakring Getränke-Hub",
        lat: 48.2124,
        lon: 16.3236,
    },
    DepotRow {
        id: "D-INZ",
        name: "Inzersdorf Frische-Hub",
        lat: 48.1448,
        lon: 16.3482,
    },
];

#[derive(Debug)]
pub struct VehicleRow {
    pub id: &'static str,
    pub label: &'static str,
    pub profile: Profile,
    pub depot: &'static str,
    pub capacity: LoadVector,
    pub skills: &'static [&'static str],
    pub fixed: f64,
    pub per_km: f64,
    pub per_hour: f64,
    pub co2: i32,
    pub reload_min: i32,
    pub color: u8,
}

const TRUCK_CAP: LoadVector = LoadVector::new(9000, 450, 18);
const VAN_CAP: LoadVector = LoadVector::new(1400, 55, 4);

pub const FLEET: [VehicleRow; 6] = [
    VehicleRow {
        id: "T1",
        label: "Truck 1",
        profile: Profile::Truck,
        depot: "D-OTK",
        capacity: TRUCK_CAP,
        skills: &["tail_lift"],
        fixed: 180.0,
        per_km: 1.10,
        per_hour: 38.0,
        co2: 700,
        reload_min: 20,
        color: 0,
    },
    VehicleRow {
        id: "T2",
        label: "Truck 2",
        profile: Profile::Truck,
        depot: "D-OTK",
        capacity: TRUCK_CAP,
        skills: &["tail_lift"],
        fixed: 180.0,
        per_km: 1.10,
        per_hour: 38.0,
        co2: 700,
        reload_min: 20,
        color: 1,
    },
    VehicleRow {
        id: "T3",
        label: "Truck 3",
        profile: Profile::Truck,
        depot: "D-INZ",
        capacity: TRUCK_CAP,
        skills: &["tail_lift"],
        fixed: 180.0,
        per_km: 1.10,
        per_hour: 38.0,
        co2: 700,
        reload_min: 20,
        color: 2,
    },
    VehicleRow {
        id: "V1",
        label: "Van 1",
        profile: Profile::Van,
        depot: "D-OTK",
        capacity: VAN_CAP,
        skills: &["inner_city_permit", "chilled_2_6c"],
        fixed: 95.0,
        per_km: 0.55,
        per_hour: 32.0,
        co2: 280,
        reload_min: 15,
        color: 3,
    },
    VehicleRow {
        id: "V2",
        label: "Van 2",
        profile: Profile::Van,
        depot: "D-INZ",
        capacity: VAN_CAP,
        skills: &["inner_city_permit", "chilled_2_6c"],
        fixed: 95.0,
        per_km: 0.55,
        per_hour: 32.0,
        co2: 280,
        reload_min: 15,
        color: 4,
    },
    VehicleRow {
        id: "V3",
        label: "Van 3",
        profile: Profile::Van,
        depot: "D-INZ",
        capacity: VAN_CAP,
        skills: &["inner_city_permit", "chilled_2_6c"],
        fixed: 95.0,
        per_km: 0.55,
        per_hour: 32.0,
        co2: 280,
        reload_min: 15,
        color: 5,
    },
];

impl VehicleRow {
    pub fn to_vehicle(&self) -> Vehicle {
        Vehicle {
            id: self.id.to_owned(),
            label: self.label.to_owned(),
            profile: self.profile,
            depot_id: self.depot.to_owned(),
            shift: SHIFT,
            capacity: self.capacity,
            skills: self.skills.iter().map(|s| (*s).to_owned()).collect(),
            fixed_cost: self.fixed,
            cost_per_km: self.per_km,
            cost_per_hour: self.per_hour,
            co2_g_per_km: self.co2,
            reload_duration: self.reload_min * 60,
            max_trips: 3,
            color_index: self.color,
        }
    }
}

/// Kind template ◇ (Appendix A.1).
#[derive(Clone, Copy, Debug)]
pub struct Template {
    pub window: (i32, i32),
    pub service_min: i32,
    pub crates: (i32, i32),
    pub pallets: (i32, i32),
    /// Share of delivered crates / pallets returned as empties.
    pub empties: (f64, f64),
    pub skill: Option<&'static str>,
}

const fn hm(h: i32, m: i32) -> i32 {
    h * 3600 + m * 60
}

pub const fn template(kind: JobKind, chilled: bool) -> Template {
    match kind {
        JobKind::InnerGastro => Template {
            window: (hm(6, 0), hm(9, 30)),
            service_min: 10,
            crates: (6, 10),
            pallets: (0, 0),
            empties: (0.8, 0.0),
            skill: Some("inner_city_permit"),
        },
        JobKind::Gastro if chilled => Template {
            window: (hm(7, 0), hm(11, 0)),
            service_min: 12,
            crates: (10, 14),
            pallets: (0, 0),
            empties: (0.8, 0.0),
            skill: Some("chilled_2_6c"),
        },
        JobKind::Gastro => Template {
            window: (hm(7, 0), hm(11, 0)),
            service_min: 12,
            crates: (12, 28),
            pallets: (0, 0),
            empties: (0.8, 0.0),
            skill: None,
        },
        JobKind::Hotel => Template {
            window: (hm(6, 0), hm(9, 0)),
            service_min: 15,
            crates: (20, 36),
            pallets: (0, 1),
            empties: (0.7, 1.0),
            skill: None,
        },
        JobKind::Supermarket => Template {
            window: (hm(6, 0), hm(12, 0)),
            service_min: 25,
            crates: (40, 80),
            pallets: (3, 5),
            empties: (0.5, 0.5),
            skill: Some("tail_lift"),
        },
        JobKind::Market => Template {
            window: (hm(8, 0), hm(13, 0)),
            service_min: 20,
            crates: (60, 100),
            pallets: (2, 4),
            empties: (0.6, 0.5),
            skill: Some("tail_lift"),
        },
        JobKind::Heuriger => Template {
            window: (hm(10, 0), hm(14, 0)),
            service_min: 15,
            crates: (20, 40),
            pallets: (0, 0),
            empties: (0.9, 0.0),
            skill: None,
        },
        JobKind::Rush => Template {
            window: (0, 0),
            service_min: 0,
            crates: (0, 0),
            pallets: (0, 0),
            empties: (0.0, 0.0),
            skill: None,
        },
    }
}

/// Inner-city override for scenario 2's twenty district-1 stops.
pub const INNER_CRUNCH: Template = Template {
    window: (hm(6, 0), hm(9, 30)),
    service_min: 10,
    crates: (6, 10),
    pallets: (0, 0),
    empties: (1.4, 0.0),
    skill: Some("inner_city_permit"),
};

#[derive(Debug)]
pub struct CustomerRow {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: JobKind,
    pub chilled: bool,
    pub district: u8,
    pub lat: f64,
    pub lon: f64,
}

macro_rules! c {
    ($id:literal, $name:literal, $kind:ident, $chilled:literal, $d:literal, $lat:literal, $lon:literal) => {
        CustomerRow {
            id: $id,
            name: $name,
            kind: JobKind::$kind,
            chilled: $chilled,
            district: $d,
            lat: $lat,
            lon: $lon,
        }
    };
}

pub const CUSTOMERS: [CustomerRow; 36] = [
    c!(
        "C01",
        "Stephansplatz Café",
        InnerGastro,
        false,
        1,
        48.2085,
        16.3731
    ),
    c!(
        "C02",
        "Kärntner Straße Bar",
        InnerGastro,
        false,
        1,
        48.2040,
        16.3704
    ),
    c!("C03", "Graben Bar", InnerGastro, false, 1, 48.2090, 16.3695),
    c!(
        "C04",
        "Schwedenplatz Imbiss",
        InnerGastro,
        false,
        1,
        48.2118,
        16.3776
    ),
    c!(
        "C05",
        "Freyung Restaurant",
        InnerGastro,
        false,
        1,
        48.2118,
        16.3655
    ),
    c!(
        "C06",
        "Albertinaplatz Café",
        InnerGastro,
        false,
        1,
        48.2045,
        16.3690
    ),
    c!("C07", "Naschmarkt Feinkost", Gastro, true, 6, 48.1986, 16.3634),
    c!("C08", "Karmelitermarkt Bistro", Gastro, true, 2, 48.2170, 16.3790),
    c!("C09", "Praterstern Lokal", Gastro, false, 2, 48.2186, 16.3920),
    c!("C10", "Rochusmarkt Gasthaus", Gastro, false, 3, 48.2030, 16.3920),
    c!(
        "C11",
        "Wiedner Hauptstraße Beisl",
        Gastro,
        false,
        4,
        48.1930,
        16.3670
    ),
    c!("C12", "Margaretenplatz Café", Gastro, false, 5, 48.1915, 16.3590),
    c!(
        "C13",
        "Mariahilfer Straße Gastro",
        Gastro,
        false,
        6,
        48.1975,
        16.3480
    ),
    c!("C14", "Spittelberg Wirtshaus", Gastro, true, 7, 48.2035, 16.3550),
    c!(
        "C15",
        "Josefstädter Straße Café",
        Gastro,
        false,
        8,
        48.2105,
        16.3480
    ),
    c!(
        "C16",
        "Alser Straße Campus-Lokal",
        Gastro,
        false,
        9,
        48.2150,
        16.3520
    ),
    c!("C17", "Brunnenmarkt Lokal", Gastro, true, 16, 48.2130, 16.3370),
    c!("C18", "Donaukanal Strandbar", Gastro, false, 2, 48.2115, 16.3840),
    c!("C19", "Hauptbahnhof Hotel", Hotel, false, 10, 48.1852, 16.3761),
    c!("C20", "Westbahnhof Hotel", Hotel, false, 15, 48.1968, 16.3380),
    c!("C21", "Schönbrunn Hotel", Hotel, false, 13, 48.1870, 16.3040),
    c!("C22", "Handelskai Hotel", Hotel, false, 20, 48.2410, 16.3860),
    c!(
        "C23",
        "Favoriten Supermarkt",
        Supermarket,
        false,
        10,
        48.1745,
        16.3780
    ),
    c!(
        "C24",
        "Simmering Supermarkt",
        Supermarket,
        false,
        11,
        48.1700,
        16.4200
    ),
    c!(
        "C25",
        "Meidling Supermarkt",
        Supermarket,
        false,
        12,
        48.1780,
        16.3300
    ),
    c!(
        "C26",
        "Floridsdorf Supermarkt",
        Supermarket,
        false,
        21,
        48.2570,
        16.3990
    ),
    c!(
        "C27",
        "Seestadt Aspern Markt",
        Supermarket,
        false,
        22,
        48.2250,
        16.5080
    ),
    c!("C28", "Kagran Getränkemarkt", Market, false, 22, 48.2430, 16.4340),
    c!(
        "C29",
        "Hütteldorf Getränkemarkt",
        Market,
        false,
        14,
        48.1970,
        16.2610
    ),
    c!(
        "C30",
        "Liesing Getränkemarkt",
        Market,
        false,
        23,
        48.1350,
        16.2840
    ),
    c!("C31", "Grinzing Heuriger", Heuriger, false, 19, 48.2560, 16.3410),
    c!("C32", "Nussdorf Heuriger", Heuriger, false, 19, 48.2600, 16.3640),
    c!(
        "C33",
        "Stammersdorf Heuriger",
        Heuriger,
        false,
        21,
        48.3020,
        16.4120
    ),
    c!("C34", "Neustift Heuriger", Heuriger, false, 19, 48.2480, 16.3020),
    c!("C35", "Mauer Heuriger", Heuriger, false, 23, 48.1500, 16.2680),
    c!("C36", "Oberlaa Heuriger", Heuriger, false, 10, 48.1420, 16.4000),
];

pub const INNER: [(&str, &str, f64, f64); 20] = [
    ("I01", "Stephansplatz Café", 48.2085, 16.3731),
    ("I02", "Graben Bar", 48.2090, 16.3695),
    ("I03", "Kohlmarkt Konditorei", 48.2093, 16.3672),
    ("I04", "Michaelerplatz Café", 48.2081, 16.3667),
    ("I05", "Kärntner Straße Bar", 48.2040, 16.3704),
    ("I06", "Neuer Markt Restaurant", 48.2058, 16.3703),
    ("I07", "Albertinaplatz Café", 48.2045, 16.3690),
    ("I08", "Schwedenplatz Imbiss", 48.2118, 16.3776),
    ("I09", "Hoher Markt Beisl", 48.2107, 16.3729),
    ("I10", "Judenplatz Lokal", 48.2116, 16.3694),
    ("I11", "Am Hof Restaurant", 48.2108, 16.3677),
    ("I12", "Freyung Restaurant", 48.2118, 16.3655),
    ("I13", "Schottentor Café", 48.2146, 16.3625),
    ("I14", "Rudolfsplatz Bistro", 48.2138, 16.3722),
    ("I15", "Fleischmarkt Gasthaus", 48.2105, 16.3760),
    ("I16", "Wollzeile Weinbar", 48.2085, 16.3765),
    ("I17", "Stubentor Lokal", 48.2072, 16.3795),
    ("I18", "Schwarzenbergplatz Café", 48.2010, 16.3740),
    ("I19", "Opernring Bar", 48.2025, 16.3690),
    ("I20", "Burgring Café", 48.2045, 16.3655),
];

/// Rush-order presets (Appendix A.4): `(id, title en, title de, pickup, service s, skill)`.
#[derive(Debug)]
pub struct RushPreset {
    pub id: &'static str,
    pub title_en: &'static str,
    pub title_de: &'static str,
    pub pickup: LoadVector,
    pub service_s: i32,
    pub skill: Option<&'static str>,
}

pub const RUSH_PRESETS: [RushPreset; 3] = [
    RushPreset {
        id: "cafe_empties",
        title_en: "Café empties pickup",
        title_de: "Leergut-Abholung Café",
        pickup: LoadVector::new(36, 12, 0),
        service_s: 480,
        skill: None,
    },
    RushPreset {
        id: "keg_return",
        title_en: "Event keg return",
        title_de: "Fass-Rückholung Event",
        pickup: LoadVector::new(300, 20, 0),
        service_s: 720,
        skill: None,
    },
    RushPreset {
        id: "pallet_return",
        title_en: "Market pallet return",
        title_de: "Paletten-Rückholung Markt",
        pickup: LoadVector::new(75, 0, 3),
        service_s: 900,
        skill: Some("tail_lift"),
    },
];
