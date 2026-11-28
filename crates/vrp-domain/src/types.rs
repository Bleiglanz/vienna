//! Domain types of §5.1.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub type Seconds = i32;
pub type Meters = i32;
pub type Cost = f64;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GeoPoint {
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TimeWindow {
    pub start: Seconds,
    pub end: Seconds,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LoadVector {
    pub weight_kg: i32,
    pub crates: i32,
    pub pallets: i32,
}

impl LoadVector {
    pub const ZERO: Self = Self {
        weight_kg: 0,
        crates: 0,
        pallets: 0,
    };

    pub const fn new(weight_kg: i32, crates: i32, pallets: i32) -> Self {
        Self {
            weight_kg,
            crates,
            pallets,
        }
    }

    #[must_use]
    pub const fn add(self, o: Self) -> Self {
        Self::new(
            self.weight_kg + o.weight_kg,
            self.crates + o.crates,
            self.pallets + o.pallets,
        )
    }

    #[must_use]
    pub const fn sub(self, o: Self) -> Self {
        Self::new(
            self.weight_kg - o.weight_kg,
            self.crates - o.crates,
            self.pallets - o.pallets,
        )
    }

    #[must_use]
    pub fn max(self, o: Self) -> Self {
        Self::new(
            self.weight_kg.max(o.weight_kg),
            self.crates.max(o.crates),
            self.pallets.max(o.pallets),
        )
    }

    pub const fn is_zero(self) -> bool {
        self.weight_kg == 0 && self.crates == 0 && self.pallets == 0
    }

    /// `(dimension name, value)` in the fixed order weight, crates, pallets.
    pub const fn dims(self) -> [(&'static str, i32); 3] {
        [
            ("weight_kg", self.weight_kg),
            ("crates", self.crates),
            ("pallets", self.pallets),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Profile {
    Truck,
    Van,
}

impl Profile {
    pub const ALL: [Self; 2] = [Self::Truck, Self::Van];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PerProfile<T> {
    pub truck: T,
    pub van: T,
}

impl<T> PerProfile<T> {
    pub const fn get(&self, p: Profile) -> &T {
        match p {
            Profile::Truck => &self.truck,
            Profile::Van => &self.van,
        }
    }

    pub const fn get_mut(&mut self, p: Profile) -> &mut T {
        match p {
            Profile::Truck => &mut self.truck,
            Profile::Van => &mut self.van,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SnappedPoint {
    pub node: u32,
    pub point: GeoPoint,
    pub offset_m: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Location {
    /// Where the pin is drawn.
    pub requested: GeoPoint,
    /// Where each profile reaches the road network.
    pub snapped: PerProfile<SnappedPoint>,
}

/// `[from][to]`, indices into `Problem.locations`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Matrix {
    pub durations_s: PerProfile<Vec<Vec<Seconds>>>,
    pub distances_m: PerProfile<Vec<Vec<Meters>>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Depot {
    pub id: String,
    pub name: String,
    pub location: u32,
}

/// EU 561/2006, simplified: one uninterrupted break after at most `max_continuous_driving`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DrivingRules {
    pub max_continuous_driving: Seconds,
    pub break_duration: Seconds,
}

impl Default for DrivingRules {
    fn default() -> Self {
        Self {
            max_continuous_driving: 16_200,
            break_duration: 2_700,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Vehicle {
    pub id: String,
    pub label: String,
    pub profile: Profile,
    /// Every trip starts and ends here.
    pub depot_id: String,
    pub shift: TimeWindow,
    pub capacity: LoadVector,
    pub skills: Vec<String>,
    /// Once per day if the vehicle is used.
    pub fixed_cost: Cost,
    pub cost_per_km: Cost,
    pub cost_per_hour: Cost,
    pub co2_g_per_km: i32,
    /// Time at the depot between two trips.
    pub reload_duration: Seconds,
    pub max_trips: u8,
    pub color_index: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum JobKind {
    InnerGastro,
    Gastro,
    Hotel,
    Supermarket,
    Market,
    Heuriger,
    Rush,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum JobOrigin {
    Scheduled,
    Rush { injected_at: Seconds, preset: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Job {
    pub id: String,
    pub customer_name: String,
    pub kind: JobKind,
    pub origin: JobOrigin,
    /// 1..=23; 0 = outside Vienna.
    pub district: u8,
    pub location: u32,
    /// `end` = latest service start.
    pub time_window: TimeWindow,
    pub service_duration: Seconds,
    /// Unloaded here; loaded at the depot at trip start.
    pub delivery: LoadVector,
    /// Loaded here; unloaded at the depot at trip end.
    pub pickup_empties: LoadVector,
    pub required_skills: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Problem {
    pub scenario_id: String,
    pub graph_version: String,
    pub rules: DrivingRules,
    pub locations: Vec<Location>,
    pub depots: Vec<Depot>,
    pub matrix: Matrix,
    pub vehicles: Vec<Vehicle>,
    pub jobs: Vec<Job>,
}

// ---- Plan: the only thing users and engines produce ----

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum RouteItem {
    Stop { job_id: String },
    Break,
    Reload,
}

impl RouteItem {
    pub fn stop(job_id: impl Into<String>) -> Self {
        Self::Stop {
            job_id: job_id.into(),
        }
    }

    pub fn job_id(&self) -> Option<&str> {
        match self {
            Self::Stop { job_id } => Some(job_id),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RoutePlan {
    pub vehicle_id: String,
    pub items: Vec<RouteItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Plan {
    pub routes: Vec<RoutePlan>,
    pub unassigned: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum Violation {
    LateArrival {
        late_by_s: Seconds,
    },
    /// `dimension`: `weight_kg` | `crates` | `pallets`.
    CapacityExceeded {
        dimension: String,
        excess: i32,
    },
    MissingSkill {
        skill: String,
    },
    ShiftOverrun {
        by_s: Seconds,
    },
    /// More than 4.5 h driving without a break.
    DrivingLimitExceeded {
        over_s: Seconds,
    },
}

/// `seq`: 1-based among the route's stops.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum ActivityKind {
    Stop { job_id: String, seq: u32 },
    Break,
    Reload,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Activity {
    pub kind: ActivityKind,
    pub item_index: u32,
    pub trip: u8,
    pub locked: bool,
    pub arrival: Seconds,
    pub wait: Seconds,
    pub start: Seconds,
    pub end: Seconds,
    pub load_after: LoadVector,
    /// After arriving here.
    pub drive_since_break_s: Seconds,
    pub violations: Vec<Violation>,
}

/// One per movement, including returns to the depot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Leg {
    pub from_location: u32,
    pub to_location: u32,
    pub trip: u8,
    pub depart: Seconds,
    pub arrive: Seconds,
    pub distance_m: Meters,
    pub duration_s: Seconds,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EvaluatedRoute {
    pub vehicle_id: String,
    pub used: bool,
    pub disabled_at: Option<Seconds>,
    pub depart: Seconds,
    pub back: Seconds,
    pub trips: u8,
    pub distance_m: Meters,
    pub driving_s: Seconds,
    pub waiting_s: Seconds,
    pub service_s: Seconds,
    pub break_s: Seconds,
    pub reload_s: Seconds,
    pub max_drive_since_break_s: Seconds,
    pub cost: Cost,
    pub co2_kg: f64,
    pub start_load: LoadVector,
    pub peak_load: LoadVector,
    pub activities: Vec<Activity>,
    pub legs: Vec<Leg>,
    /// Route-level: first-trip start load, return leg, shift.
    pub violations: Vec<Violation>,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Kpis {
    pub total_cost: Cost,
    pub total_distance_m: Meters,
    pub vehicles_used: u32,
    pub vehicles_available: u32,
    pub trip_count: u32,
    pub total_wait_s: Seconds,
    pub violation_count: u32,
    pub unassigned_count: u32,
    pub stops_assigned: u32,
    pub co2_kg: f64,
    /// 0.0 when `stops_assigned == 0`.
    pub cost_per_stop: Cost,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EvaluatedPlan {
    pub routes: Vec<EvaluatedRoute>,
    pub kpis: Kpis,
}

impl EvaluatedRoute {
    /// Number of violations on this route, activity-level and route-level.
    pub fn violation_count(&self) -> usize {
        self.violations.len() + self.activities.iter().map(|a| a.violations.len()).sum::<usize>()
    }
}
