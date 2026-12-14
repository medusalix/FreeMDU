//! Device support for the G 1275 SCVI dishwasher.
//!
//! Supports appliances with software ID 1856, which use a Renesas M16C control board.
//! Unlike the other supported appliances, the firmware runs on an M16C core,
//! so all addresses below refer to its RAM (readable up to 0x53ff via the diagnostic interface).
//!
//! This module is read-only. The actuator names were checked on a running machine
//! with the service-mode component test; a few operating states are still inferred.
//!
//! This fully integrated model has no start key. A program is selected with the door open
//! and starts when the door is closed; closing the door on the delay screen starts the
//! delay countdown instead. Unlike the other supported appliances, the program state
//! is owned by a state machine in a separate RTOS task, so a program cannot be started
//! by simply writing a state variable.
//!
//! A dishwasher instance can be obtained using [`Dishwasher::connect`],
//! giving access to all device-specific methods the appliance offers.
//!
//! Alternatively, use [`device::connect`](crate::device::connect) to automatically detect
//! the device's software ID and return an appropriate device instance.

use crate::device::{
    Action, Date, Device, DeviceKind, Error, Fault, Interface, Property, PropertyKind, Result,
    Value, private,
};
use alloc::{
    boxed::Box,
    format,
    string::{String, ToString},
    vec::Vec,
};
use bitflags_derive::{FlagsDebug, FlagsDisplay};
use core::time::Duration;
use embedded_io_async::{Read, Write};
use strum::{Display, FromRepr};

macro_rules! compatible_software_ids {
    () => {
        1856
    };
}
pub(super) use compatible_software_ids;

macro_rules! fault_property {
    ($id:literal, $name:literal) => {
        Property {
            kind: PropertyKind::Fault,
            id: $id,
            name: $name,
            unit: None,
        }
    };
}

const PROP_MANUFACTURING_DATE: Property = Property {
    kind: PropertyKind::General,
    id: "manufacturing_date",
    name: "Manufacturing Date",
    unit: None,
};
const PROP_OPERATING_TIME: Property = Property {
    kind: PropertyKind::General,
    id: "operating_time",
    name: "Operating Time",
    unit: None,
};
const PROP_END_SIGNAL_ENABLED: Property = Property {
    kind: PropertyKind::General,
    id: "end_signal_enabled",
    name: "End Signal Enabled",
    unit: None,
};
const PROP_WATER_HARDNESS: Property = Property {
    kind: PropertyKind::General,
    id: "water_hardness",
    name: "Water Hardness Setting",
    unit: Some("°dH"),
};
const PROP_RINSE_AID_AMOUNT: Property = Property {
    kind: PropertyKind::General,
    id: "rinse_aid_amount",
    name: "Rinse Aid Dosing",
    unit: Some("mL"),
};
const PROP_AUTOMATIC_ADJUSTMENT: Property = Property {
    kind: PropertyKind::General,
    id: "automatic_adjustment",
    name: "Sensor Wash Adjustment",
    unit: None,
};
const PROP_OPERATING_STATE: Property = Property {
    kind: PropertyKind::Operation,
    id: "operating_state",
    name: "Operating State",
    unit: None,
};
const PROP_SELECTED_PROGRAM: Property = Property {
    kind: PropertyKind::Operation,
    id: "selected_program",
    name: "Selected Program",
    unit: None,
};
const PROP_PROGRAM_OPTIONS: Property = Property {
    kind: PropertyKind::Operation,
    id: "program_options",
    name: "Program Options",
    unit: None,
};
const PROP_PROGRAM_STEP: Property = Property {
    kind: PropertyKind::Operation,
    id: "program_step",
    name: "Program Step",
    unit: None,
};
const PROP_PROGRAM_ACTION: Property = Property {
    kind: PropertyKind::Operation,
    id: "program_action",
    name: "Program Action",
    unit: None,
};
const PROP_PROGRAM_PHASE: Property = Property {
    kind: PropertyKind::Operation,
    id: "program_phase",
    name: "Program Phase",
    unit: None,
};
const PROP_SOIL_LEVEL: Property = Property {
    kind: PropertyKind::Operation,
    id: "soil_level",
    name: "Soil Level",
    unit: None,
};
const PROP_PROGRAM_PHASE_CODE: Property = Property {
    kind: PropertyKind::Operation,
    id: "program_phase_code",
    name: "Program Phase Code",
    unit: None,
};
const PROP_REMAINING_TIME: Property = Property {
    kind: PropertyKind::Operation,
    id: "remaining_time",
    name: "Remaining Time",
    unit: None,
};
const PROP_TOTAL_PROGRAM_TIME: Property = Property {
    kind: PropertyKind::Operation,
    id: "total_program_time",
    name: "Total Program Time",
    unit: None,
};
const PROP_LAST_FAULT: Property = Property {
    kind: PropertyKind::Operation,
    id: "last_fault",
    name: "Last Fault",
    unit: None,
};
const PROP_ACTIVE_ACTUATORS: Property = Property {
    kind: PropertyKind::Io,
    id: "active_actuators",
    name: "Active Actuators",
    unit: None,
};
const PROP_ACTIVE_LAMPS: Property = Property {
    kind: PropertyKind::Io,
    id: "active_lamps",
    name: "Active Lamps",
    unit: None,
};
const PROP_CLOSED_SWITCHES: Property = Property {
    kind: PropertyKind::Io,
    id: "closed_switches",
    name: "Closed Switches",
    unit: None,
};
const PROP_WATER_USED: Property = Property {
    kind: PropertyKind::Io,
    id: "water_used",
    name: "Water Used",
    unit: Some("mL"),
};
const PROP_MAINS_VOLTAGE: Property = Property {
    kind: PropertyKind::Io,
    id: "mains_voltage",
    name: "Mains Voltage",
    unit: Some("V"),
};
const PROP_TURBO_ENABLED: Property = Property {
    kind: PropertyKind::Operation,
    id: "turbo_enabled",
    name: "Turbo Enabled",
    unit: None,
};
const PROP_MULTI_TAB_ENABLED: Property = Property {
    kind: PropertyKind::Operation,
    id: "multi_tab_enabled",
    name: "Kombi-Tab (Multi-Tab) Enabled",
    unit: None,
};
const PROP_DELAY_REMAINING: Property = Property {
    kind: PropertyKind::Operation,
    id: "delay_remaining",
    name: "Delay Start Remaining Time",
    unit: None,
};
const PROP_DELAY_SETTING: Property = Property {
    kind: PropertyKind::Operation,
    id: "delay_setting",
    name: "Delay Start Setting",
    unit: None,
};
const PROP_SALT_EMPTY: Property = Property {
    kind: PropertyKind::Io,
    id: "salt_empty",
    name: "Salt Empty",
    unit: None,
};
const PROP_RINSE_AID_EMPTY: Property = Property {
    kind: PropertyKind::Io,
    id: "rinse_aid_empty",
    name: "Rinse Aid Empty",
    unit: None,
};
const PROP_TARGET_TEMPERATURE: Property = Property {
    kind: PropertyKind::Operation,
    id: "target_temperature",
    name: "Target Temperature",
    unit: Some("°C"),
};
const PROP_STORED_FAULTS: Property = Property {
    kind: PropertyKind::Operation,
    id: "stored_faults",
    name: "Stored Faults",
    unit: None,
};
const PROP_TEMPERATURE: Property = Property {
    kind: PropertyKind::Io,
    id: "temperature",
    name: "Temperature",
    unit: Some("°C"),
};
const PROP_DOOR_OPEN: Property = Property {
    kind: PropertyKind::Io,
    id: "door_open",
    name: "Door Open",
    unit: None,
};
const PROP_CIRCULATION_PUMP_RUNNING: Property = Property {
    kind: PropertyKind::Io,
    id: "circulation_pump_running",
    name: "Circulation Pump Running",
    unit: None,
};
const PROP_SOFTENER_CAPACITY_LEFT: Property = Property {
    kind: PropertyKind::Io,
    id: "softener_capacity_left",
    name: "Softener Capacity Left",
    unit: Some("%"),
};
const PROP_REGENERATION_DUE: Property = Property {
    kind: PropertyKind::Io,
    id: "regeneration_due",
    name: "Softener Regeneration Due",
    unit: None,
};
const PROP_MAINS_FREQUENCY: Property = Property {
    kind: PropertyKind::Io,
    id: "mains_frequency",
    name: "Mains Frequency",
    unit: Some("Hz"),
};
const PROP_TURBIDITY: Property = Property {
    kind: PropertyKind::Io,
    id: "turbidity",
    name: "Turbidity",
    unit: Some("%"),
};
const PROP_START_ON_DOOR_CLOSE: Property = Property {
    kind: PropertyKind::Operation,
    id: "start_on_door_close",
    name: "Start On Door Close",
    unit: None,
};

const PROPERTIES: &[Property] = &[
    PROP_MANUFACTURING_DATE,
    PROP_OPERATING_TIME,
    PROP_END_SIGNAL_ENABLED,
    PROP_WATER_HARDNESS,
    PROP_RINSE_AID_AMOUNT,
    PROP_AUTOMATIC_ADJUSTMENT,
    fault_property!("fault_f1", "F1: NTC Thermistor Short"),
    fault_property!("fault_f2", "F2: NTC Thermistor Open"),
    fault_property!("fault_f11", "F11: Drainage"),
    fault_property!("fault_f12", "F12: Water Inlet Start"),
    fault_property!("fault_f13", "F13: Water Inlet End"),
    fault_property!("fault_f14", "F14: Pressure Switch Inlet"),
    fault_property!("fault_f18", "F18: Flow Meter Stationary"),
    fault_property!("fault_f19", "F19: Flow Meter Stiff"),
    fault_property!("fault_f24", "F24: Heating Relay"),
    fault_property!("fault_f25", "F25: Desired Temperature"),
    fault_property!("fault_f26", "F26: Boiling Protection"),
    fault_property!("fault_f32", "F32: Second Door Contact"),
    fault_property!("fault_f33", "F33: Second Door Contact"),
    fault_property!("fault_f36", "F36: Second Door Contact"),
    fault_property!("fault_f40", "F40: Electronic Unit"),
    fault_property!("fault_f42", "F42: Mains Frequency"),
    fault_property!("fault_f51", "F51: Heater Pressure Switch"),
    fault_property!("fault_f52", "F52: Heater Pressure Switch"),
    fault_property!("fault_f63", "F63: Slide Shutter"),
    fault_property!("fault_f68", "F68: Circulation Pump Run-On"),
    fault_property!("fault_f69", "F69: Circulation Pump Blocked"),
    fault_property!("fault_f70", "F70: Float Switch"),
    fault_property!("fault_f78", "F78: Safety Monitor"),
    fault_property!("fault_f79", "F79: Safety Monitor"),
    fault_property!("fault_f84", "F84: Slide Shutter"),
    fault_property!("fault_f85", "F85: Slide Shutter"),
    fault_property!("fault_f86", "F86: Salt Lid Reed Switch"),
    fault_property!("fault_f87", "F87: Sensor Softener"),
    fault_property!("fault_f88", "F88: Turbidity Sensor"),
    fault_property!("fault_f91", "F91: Load Size"),
    PROP_OPERATING_STATE,
    PROP_SELECTED_PROGRAM,
    PROP_PROGRAM_OPTIONS,
    PROP_TURBO_ENABLED,
    PROP_MULTI_TAB_ENABLED,
    PROP_PROGRAM_STEP,
    PROP_PROGRAM_ACTION,
    PROP_PROGRAM_PHASE,
    PROP_SOIL_LEVEL,
    PROP_PROGRAM_PHASE_CODE,
    PROP_REMAINING_TIME,
    PROP_TOTAL_PROGRAM_TIME,
    PROP_TARGET_TEMPERATURE,
    PROP_DELAY_SETTING,
    PROP_DELAY_REMAINING,
    PROP_START_ON_DOOR_CLOSE,
    PROP_SALT_EMPTY,
    PROP_RINSE_AID_EMPTY,
    PROP_LAST_FAULT,
    PROP_STORED_FAULTS,
    PROP_TEMPERATURE,
    PROP_DOOR_OPEN,
    PROP_CIRCULATION_PUMP_RUNNING,
    PROP_SOFTENER_CAPACITY_LEFT,
    PROP_REGENERATION_DUE,
    PROP_TURBIDITY,
    PROP_ACTIVE_ACTUATORS,
    PROP_CLOSED_SWITCHES,
    PROP_ACTIVE_LAMPS,
    PROP_WATER_USED,
    PROP_MAINS_VOLTAGE,
    PROP_MAINS_FREQUENCY,
];

/// Phase code of each program action, from the action table at 0xcb479 (82 entries).
///
/// The firmware reports these codes when an action starts. The flash is not readable
/// via the diagnostic interface, so the table is copied here.
/// Groups: 500 set run mode, 1000-2600 decision steps (no outputs), 10000s water inlet,
/// 15000s circulation without heating, 20000s heating, 25000 detergent dosing,
/// 25100 rinse aid dosing, 30000s drain, 35000s drying fan, 40000s softener reactivation,
/// 45000s drain pump only, 55000 wait, 60000-62000 sensor and bookkeeping steps,
/// 63000s service test program steps, 59000 unknown.
const ACTION_PHASE_CODES: [u16; 82] = [
    500, 10000, 10200, 15000, 15100, 15200, 20000, 20100, 20200, 25000, 25100, 30000, 30100, 30200,
    35000, 40000, 40100, 40200, 40300, 55000, 45000, 1000, 1100, 1200, 1300, 45100, 10100, 1400,
    60000, 60100, 60200, 1500, 1600, 1700, 1800, 1900, 2000, 2100, 2200, 2300, 60300, 63000, 63010,
    63020, 63030, 63040, 63050, 63060, 63070, 63080, 63090, 63100, 63110, 63120, 63130, 63140,
    61000, 10300, 63150, 35100, 2400, 2500, 30300, 30400, 2600, 10400, 15300, 61100, 62000, 60400,
    60500, 60600, 61200, 1950, 63160, 63170, 2700, 60700, 60800, 2800, 2900, 59000,
];

/// Dishwasher fault code.
///
/// The value is the F-number shown by the appliance.
/// F15 (hot water) is also reported by the firmware but has no fault-memory bit.
#[derive(FromRepr, Display, PartialEq, Eq, Copy, Clone, Debug)]
#[repr(u8)]
pub enum FaultCode {
    /// NTC thermistor short circuit (filtered ADC value at its maximum).
    NtcThermistorShort = 1,
    /// NTC thermistor open circuit.
    NtcThermistorOpen = 2,
    /// Drainage fault.
    Drainage = 11,
    /// Water inlet fault at the start of the inlet phase.
    WaterInletStart = 12,
    /// Water inlet fault at the end of the inlet phase.
    WaterInletEnd = 13,
    /// Heater pressure switch fault during the inlet phase.
    PressureSwitchInlet = 14,
    /// Flow meter does not produce pulses.
    FlowMeterStationary = 18,
    /// Flow meter stiff.
    FlowMeterStiff = 19,
    /// Heating relay contact fault.
    HeatingRelay = 24,
    /// Desired temperature not reached.
    DesiredTemperature = 25,
    /// Boiling protection.
    BoilingProtection = 26,
    /// Second door contact fault (only with configuration option 0x4000).
    SecondDoorContact32 = 32,
    /// Second door contact fault (only with configuration option 0x4000).
    SecondDoorContact33 = 33,
    /// Second door contact fault (only with configuration option 0x4000).
    SecondDoorContact36 = 36,
    /// Electronic unit fault.
    ElectronicUnit = 40,
    /// Mains frequency outside 50/60 Hz ± 5 Hz.
    MainsFrequency = 42,
    /// Heater pressure switch fault.
    HeaterPressureSwitch51 = 51,
    /// Heater pressure switch fault.
    HeaterPressureSwitch52 = 52,
    /// Slide shutter fault.
    SlideShutter63 = 63,
    /// Circulation pump run-on fault.
    CirculationPumpRunOn = 68,
    /// Circulation pump blocked.
    CirculationPumpBlocked = 69,
    /// Float switch (water in the base) triggered.
    FloatSwitch = 70,
    /// Safety monitor fault (meaning unknown).
    SafetyMonitor78 = 78,
    /// Safety monitor fault (meaning unknown).
    SafetyMonitor79 = 79,
    /// Slide shutter fault.
    SlideShutter84 = 84,
    /// Slide shutter fault.
    SlideShutter85 = 85,
    /// Salt lid reed switch fault.
    SaltLid = 86,
    /// Sensor softener fault (only with configuration option 0x0100).
    SensorSoftener = 87,
    /// Turbidity sensor fault.
    TurbiditySensor = 88,
    /// Load size fault.
    LoadSize = 91,
}

impl FaultCode {
    /// Internal fault indices used by the firmware's fault memory.
    ///
    /// Index `n` is stored as bit `n - 1` of the 48-bit fault masks.
    /// F40 has two indices (startup check and electronic unit check).
    fn indices(self) -> &'static [u8] {
        match self {
            Self::FloatSwitch => &[0x01],
            Self::HeatingRelay => &[0x02],
            Self::HeaterPressureSwitch51 => &[0x03],
            Self::HeaterPressureSwitch52 => &[0x04],
            Self::PressureSwitchInlet => &[0x05],
            Self::Drainage => &[0x06],
            Self::CirculationPumpRunOn => &[0x09],
            Self::ElectronicUnit => &[0x0a, 0x24],
            Self::MainsFrequency => &[0x0b],
            Self::SlideShutter63 => &[0x0c],
            Self::SlideShutter85 => &[0x0d],
            Self::WaterInletStart => &[0x0e],
            Self::WaterInletEnd => &[0x0f],
            Self::FlowMeterStationary => &[0x10],
            Self::NtcThermistorShort => &[0x11],
            Self::NtcThermistorOpen => &[0x12],
            Self::DesiredTemperature => &[0x13],
            Self::BoilingProtection => &[0x14],
            Self::SaltLid => &[0x15],
            Self::SensorSoftener => &[0x16],
            Self::TurbiditySensor => &[0x17],
            Self::FlowMeterStiff => &[0x19],
            Self::SlideShutter84 => &[0x1a],
            Self::CirculationPumpBlocked => &[0x1b],
            Self::LoadSize => &[0x23],
            Self::SecondDoorContact32 => &[0x25],
            Self::SecondDoorContact33 => &[0x26],
            Self::SecondDoorContact36 => &[0x27],
            Self::SafetyMonitor78 => &[0x28],
            Self::SafetyMonitor79 => &[0x29],
        }
    }

    fn from_index(index: u8) -> Option<Self> {
        (0..=91)
            .filter_map(Self::from_repr)
            .find(|code| code.indices().contains(&index))
    }
}

/// Operating state.
///
/// Set by the handlers of the operating state transition table at 0xcbb99.
/// Names marked "inferred" are derived from what the handlers do
/// and have not been verified on a running machine.
#[derive(FromRepr, Display, PartialEq, Eq, Copy, Clone, Debug)]
#[repr(u8)]
pub enum OperatingState {
    /// Program running.
    Running = 0x00,
    /// Idle or ready to start.
    Idle = 0x01,
    /// Stop/cancel requested (start command with kind 0); the machine then returns to idle.
    Stopping = 0x02,
    /// Program finished (remaining time blanked).
    Finished = 0x03,
    /// Door opened during a program (program paused).
    DoorOpen = 0x04,
    /// Program aborted (inferred).
    Aborted = 0x05,
    /// Delayed start pending: the user interface counts the delay down
    /// and sends the start command when it reaches zero.
    DelayStart = 0x06,
    /// Special mode entered from power-up only; disarms the power-fail monitor. Meaning unknown.
    State7 = 0x07,
    /// Program aborted, variant with remaining time blanked (inferred).
    Aborted8 = 0x08,
    /// Settings mode: entered by holding the program key for 4 seconds while switching on.
    ///
    /// The Turbo/Kombi-Tab key then selects the setting (water hardness, rinse aid amount,
    /// end signal, Sensor wash adjustment, factory reset) and the program key changes its value.
    SettingsMode = 0x09,
    /// Service mode: software ID, fault memory, component test, operating hours,
    /// LED and buzzer test.
    ///
    /// Entered by holding the program key while switching on, releasing it within 4 s,
    /// then pressing it three more times and holding the last press for 4 s
    /// (all within 10 s of switching on), or via the diagnostic command byte at 0x189f.
    ServiceMode = 0x0a,
    /// Service programming mode (inferred): entered like the service mode,
    /// but with five presses after the first release.
    ServiceProgramming = 0x0b,
    /// Service test program running (inferred).
    TestProgram = 0x0c,
}

/// Dishwashing program.
///
/// The value is the program number (index into the firmware's program table).
/// This unit offers programs 9, 4, 10, 5, 3 and 1, in that order on the panel.
/// Names are taken from the English user manual and match the target temperatures of
/// each program's heating steps.
#[derive(FromRepr, Display, PartialEq, Eq, Copy, Clone, Debug)]
#[repr(u8)]
pub enum Program {
    /// No program selected.
    None = 0,
    /// Pots & pans program, 75 °C.
    #[strum(to_string = "Pots & Pans 75 °C")]
    PotsAndPans75 = 1,
    /// Energy save program, 45 °C.
    #[strum(to_string = "Energy Save")]
    EnergySave = 3,
    /// Quick wash program, 40 °C. Combined with Turbo: cold pre-rinse without heating.
    #[strum(to_string = "Quick Wash 40 °C")]
    QuickWash40 = 4,
    /// Light soiling program, 50 °C.
    #[strum(to_string = "Light Soiling 50 °C")]
    LightSoiling50 = 5,
    /// Sensor wash program, 45-65 °C, controlled by the turbidity sensor.
    #[strum(to_string = "Sensor Wash")]
    SensorWash = 9,
    /// Sensor wash gentle program with glass care, 40-48 °C, controlled by the turbidity
    /// sensor with lower temperatures.
    #[strum(to_string = "Sensor Wash Gentle")]
    SensorWashGentle = 10,
}

/// Soil level determined by the turbidity sensor in the main wash.
///
/// Only the sensor programs (Sensor Wash and Sensor Wash Gentle) measure it. The firmware ranks the wash
/// water in five bands of light loss and refines each band with the 30-second integral
/// (levels 1-30, 1 = dirtiest); the level selects the main-wash temperature and duration.
#[derive(Display, PartialEq, Eq, Copy, Clone, Debug)]
pub enum SoilLevel {
    /// Not determined (yet), or not a sensor program.
    None,
    /// Measurement not valid; the program uses its default main wash.
    NotMeasured,
    /// Levels 1-6: more than about 66 % light loss in Sensor Wash.
    VeryHeavy,
    /// Levels 7-12.
    Heavy,
    /// Levels 13-18.
    Medium,
    /// Levels 19-24.
    Light,
    /// Levels 25-30: clearest water.
    VeryLight,
}

impl SoilLevel {
    fn from_level(level: u8) -> Self {
        match level {
            1..=6 => Self::VeryHeavy,
            7..=12 => Self::Heavy,
            13..=18 => Self::Medium,
            19..=24 => Self::Light,
            25..=30 => Self::VeryLight,
            31 => Self::NotMeasured,
            _ => Self::None,
        }
    }
}

/// Dishwashing program phase.
///
/// Derived from the ID of the current program step: the program definitions number
/// their steps in blocks of 1000 per phase. The blocks after the main wash and the two
/// rinses (3xxx, 5xxx, 7xxx) do not only drain: they often start with more circulation
/// (e.g. about 25 minutes at step 3400 in the Sensor Wash program) before the drain step.
/// Such steps are reported as the preceding wash or rinse phase, so the drain phases
/// only appear once the water is pumped out.
#[derive(Display, PartialEq, Eq, Copy, Clone, Debug)]
pub enum ProgramPhase {
    /// Program start (steps 0-999).
    Start,
    /// Pre-wash (steps 1000-1999).
    PreWash,
    /// Main wash, including detergent dosing, heating and the circulation that
    /// continues in the following block (steps 2000-2999, and 3000-3999 before the drain).
    MainWash,
    /// Drain after the main wash (steps 3000-3999, from the drain step on).
    MainWashDrain,
    /// Interim rinse (steps 4000-4999, and 5000-5999 before the drain).
    InterimRinse,
    /// Drain after the interim rinse (steps 5000-5999, from the drain step on).
    InterimRinseDrain,
    /// Final rinse, including rinse aid dosing and heating
    /// (steps 6000-6999, and 7000-7999 before the drain).
    FinalRinse,
    /// Drain after the final rinse (steps 7000-7999, from the drain step on).
    FinalRinseDrain,
    /// Drying (steps 8000-8999).
    Drying,
    /// Program end (steps from 9000, or no step).
    Finish,
}

impl ProgramPhase {
    /// Determines the phase from the step ID and the phase code of the step's action.
    ///
    /// In the drain blocks, actions with water in the tub (inlet 10000s, circulation
    /// 15000s, heating 20000s, dosing 25000s) still belong to the preceding wash or rinse.
    /// Everything else there (drain 30000s / 45000s, waits, sensor and decision steps)
    /// counts as the drain phase.
    fn from_step(id: u16, phase_code: Option<u16>) -> Self {
        let washing = matches!(phase_code, Some(10000..=29999));

        match id / 1000 {
            0 => Self::Start,
            1 => Self::PreWash,
            2 => Self::MainWash,
            3 if washing => Self::MainWash,
            3 => Self::MainWashDrain,
            4 => Self::InterimRinse,
            5 if washing => Self::InterimRinse,
            5 => Self::InterimRinseDrain,
            6 => Self::FinalRinse,
            7 if washing => Self::FinalRinse,
            7 => Self::FinalRinseDrain,
            8 => Self::Drying,
            _ => Self::Finish,
        }
    }
}

bitflags::bitflags! {
    /// Dishwasher actuator.
    ///
    /// The low byte is the relay request byte at 0x4558, the high byte the one at 0x4559.
    /// Names were checked on the machine with the service-mode component test
    /// (U steps, see the notes); the slide shutter was too quiet to confirm by ear.
    #[derive(FlagsDisplay, FlagsDebug, PartialEq, Eq, Copy, Clone)]
    pub struct Actuator: u16 {
        /// Combination dispenser Y50: switched by action 9 (phase 25000) in the main wash
        /// and action 10 (phase 25100) in the final rinse, i.e. detergent and rinse aid dosing.
        /// Component test U10 opens the detergent flap.
        const Dispenser = 0x0001;
        /// Reactivation valve Y38: the output of the softener reactivation step
        /// (action 15, phase 40000). Component test U13.
        const ReactivationValve = 0x0002;
        /// Water inlet valve Y2, switched by all water inlet actions.
        const InletValve = 0x0004;
        /// Water hardness (EGS) valve Y5: switched together with the inlet valve.
        /// Component test U5 switches it alone.
        const EgsValve = 0x0008;
        /// Second valve of the reactivation step, only switched with configuration option 0x0001
        /// (not used on this unit).
        const Output0020 = 0x0020;
        /// Drain pump M8, switched by the drain actions (which report F11).
        const DrainPump = 0x0200;
        /// Drying fan M2: switched in the drying phase (action 14)
        /// and after the program end (action 59). Component test U14.
        const DryingFan = 0x0400;
        /// Slide shutter motor (only with configuration option 0x0004).
        const SlideShutter = 0x0800;
        /// Circulation pump run request; the speed is set via Timer A4 PWM.
        const CirculationPump = 0x1000;
        /// Heater relay, switched by the heating actions (which report F25).
        const Heater = 0x2000;
    }
}

bitflags::bitflags! {
    /// Control panel lamp.
    ///
    /// Decoded from the lamp images the firmware shifts out to the panel.
    /// The salt lamp is not included: it is the optical transmitter LED and is not
    /// driven while the diagnostic interface is in use. For the same reason the firmware
    /// keeps the rinse aid lamp dark once a diagnostic session has been opened.
    #[derive(FlagsDisplay, FlagsDebug, PartialEq, Eq, Copy, Clone)]
    pub struct Lamp: u16 {
        /// Program lamp 1 (Sensor Wash).
        const Program1 = 0x0001;
        /// Program lamp 2 (Quick Wash 40 °C).
        const Program2 = 0x0002;
        /// Program lamp 3 (Sensor Wash Gentle).
        const Program3 = 0x0004;
        /// Program lamp 4 (Light Soiling 50 °C).
        const Program4 = 0x0008;
        /// Program lamp 5 (Energy Save).
        const Program5 = 0x0010;
        /// Program lamp 6 (Pots & Pans 75 °C).
        const Program6 = 0x0020;
        /// On lamp.
        const On = 0x0040;
        /// Delay start lamp.
        const DelayStart = 0x0080;
        /// Turbo lamp.
        const Turbo = 0x0100;
        /// Kombi-Tab (Multi-Tab) lamp.
        const KombiTab = 0x0200;
        /// Water inlet / drain fault lamp ("Inntak/Avløp").
        const InletDrain = 0x0400;
        /// Rinse aid lamp.
        const RinseAid = 0x0800;
    }
}

bitflags::bitflags! {
    /// Dishwasher switch status.
    ///
    /// Same layout as the input byte the firmware packs for the service tool (0x18a0).
    #[derive(FlagsDisplay, FlagsDebug, PartialEq, Eq, Copy, Clone)]
    pub struct Switch: u8 {
        /// Door switch (P1.6), closed when the door is shut.
        const Door = 0x01;
        /// Float switch (P1.7), closed when water has collected in the base.
        const Float = 0x02;
        /// Salt reservoir reed switch B8/2 (P6.4 low; P10.6 with configuration option 0x0001),
        /// closed when the salt is low (status 111, salt lamp).
        const SaltEmpty = 0x04;
        /// Rinse aid reservoir reed switch B8/1 (P5.7 low), closed when the rinse aid is empty.
        const RinseAidEmpty = 0x08;
        /// Salt reservoir cap contact (P6.4 high), only with configuration option 0x0001,
        /// where it is monitored for F86. Not used on this unit.
        const SaltLid = 0x10;
        /// Heater pressure switch contact on P4.6 (high).
        const HeaterPressureA = 0x20;
        /// Heater pressure switch contact on P4.5 (low).
        const HeaterPressureB = 0x40;
        /// Slide shutter position switch (P1.5 low), only with configuration option 0x0004.
        const SlideShutter = 0x80;
    }
}

/// Dishwasher device implementation.
#[derive(Debug)]
pub struct Dishwasher<P> {
    intf: Interface<P>,
    software_id: u16,
}

impl<P: Read + Write> Dishwasher<P> {
    pub(crate) async fn initialize(
        mut intf: Interface<P>,
        software_id: u16,
    ) -> Result<Self, P::Error> {
        // Read access is sufficient for ReadMemory/ReadEeprom.
        // The firmware checks the key bytes individually and never forms the 16-bit value.
        intf.unlock_read_access(0x2b74).await?;

        Ok(Self { intf, software_id })
    }

    /// Queries the manufacturing date of the machine.
    pub async fn query_manufacturing_date(&mut self) -> Result<Date, P::Error> {
        // The nameplate record at the end of the EEPROM (0x3fb5-0x3fff) is copied to 0x1810 at
        // start-up; the date at EEPROM 0x3ffc / RAM 0x1825 is {year low, year high, month, day}.
        let date: [u8; 4] = self.intf.read_memory(0x1825).await?;

        Ok(Date::new(
            u16::from(date[0]) + u16::from(date[1]) * 100,
            date[2],
            date[3],
        ))
    }

    /// Queries the total operating time.
    ///
    /// Only time with a program running is counted, as shown in the service mode.
    pub async fn query_operating_time(&mut self) -> Result<Duration, P::Error> {
        // 0x3e40: sub-counter in 100 ms steps (36000 = 1 hour), 0x3e42: hours.
        // Both are saved in EEPROM block 0 at offset 0x24.
        let time: u32 = self.intf.read_memory(0x3e40).await?;
        let hours = u64::from(time >> 16);
        let tenths = u64::from(time & 0xffff);

        Ok(Duration::from_secs(hours * 3600) + Duration::from_millis(tenths * 100))
    }

    /// Queries whether the end-of-program signal is enabled (customer setting 4).
    pub async fn query_end_signal_enabled(&mut self) -> Result<bool, P::Error> {
        let value: u8 = self.intf.read_memory(0x289e).await?;

        Ok(value != 0x00)
    }

    /// Queries the programmed water hardness (customer setting 2).
    ///
    /// The value is in °dH (`0` = measured by the sensor softener, if fitted).
    pub async fn query_water_hardness(&mut self) -> Result<u8, P::Error> {
        Ok(self.intf.read_memory(0x289c).await?)
    }

    /// Queries the programmed rinse aid amount per wash in `ml` (customer setting 3, `0` to `6`).
    ///
    /// The setting is the number of dispenser pulses per rinse-aid dosing step; the service
    /// manual gives approx. 1 ml per 10 s pulse (3 ml normal). The firmware adds `setting - 3` to the step's
    /// base count of 3 and limits the result to 1-6. With `0`, rinse aid is not dosed and
    /// the rinse aid lamp stays off; with Kombi-Tab, no rinse aid is dosed either.
    pub async fn query_rinse_aid_amount(&mut self) -> Result<u8, P::Error> {
        Ok(self.intf.read_memory(0x289d).await?)
    }

    /// Queries whether the Sensor Wash adjustment is enabled (customer setting 5).
    pub async fn query_automatic_adjustment(&mut self) -> Result<bool, P::Error> {
        let flags: u8 = self.intf.read_memory(0x289b).await?;

        Ok((flags & 0x80) != 0x00)
    }

    /// Queries the status of a fault identified by its fault code.
    ///
    /// Faults may be either active in the current program
    /// or stored persistently in EEPROM from a previous occurrence.
    pub async fn query_fault(&mut self, code: FaultCode) -> Result<Fault, P::Error> {
        // fault_reaction(index) sets bit (index - 1) in two 48-bit masks:
        //   0x1e84: faults of the current run, cleared on main state transitions 2 <-> 4
        //   0x1e7e: fault memory, saved to and restored from EEPROM block 0 (offset 0x08)
        let active: [u8; 6] = self.intf.read_memory(0x1e84).await?;
        let stored: [u8; 6] = self.intf.read_memory(0x1e7e).await?;
        let is_set = |mask: &[u8; 6]| {
            code.indices().iter().any(|&idx| {
                let bit = usize::from(idx - 1);
                (mask[bit / 8] & (1 << (bit % 8))) != 0x00
            })
        };

        if is_set(&active) {
            Ok(Fault::Active(None))
        } else if is_set(&stored) {
            Ok(Fault::Stored(None))
        } else {
            Ok(Fault::Ok)
        }
    }

    /// Queries the internal fault index of the most recently tripped fault monitor.
    ///
    /// Returns `None` if no fault has been recorded since the last reset.
    pub async fn query_last_fault(&mut self) -> Result<Option<FaultCode>, P::Error> {
        match self.intf.read_memory::<u8, 1>(0x1e8a).await? {
            0x00 => Ok(None),
            idx => FaultCode::from_index(idx)
                .map(Some)
                .ok_or(Error::UnexpectedMemoryValue),
        }
    }

    /// Queries the operating state.
    pub async fn query_operating_state(&mut self) -> Result<OperatingState, P::Error> {
        OperatingState::from_repr(self.intf.read_memory(0x075e).await?)
            .ok_or(Error::UnexpectedMemoryValue)
    }

    /// Queries the selected program.
    pub async fn query_selected_program(&mut self) -> Result<Program, P::Error> {
        Program::from_repr(self.intf.read_memory(0x293a).await?).ok_or(Error::UnexpectedMemoryValue)
    }

    /// Queries the raw program option byte sent with the program selection.
    pub async fn query_program_options(&mut self) -> Result<u8, P::Error> {
        Ok(self.intf.read_memory(0x293b).await?)
    }

    /// Reads the address of the current step record.
    ///
    /// Returns `None` if no program is loaded. The pointer at 0x3dc5 is zero until the
    /// first program has been loaded (e.g. in the settings mode entered at power-on),
    /// and reading address zero makes the appliance stop responding.
    async fn read_step_pointer(&mut self) -> Result<Option<u32>, P::Error> {
        // A program is a linked list of 0x898 bytes of step records at 0x2c8f
        let ptr: u16 = self.intf.read_memory(0x3dc5).await?;

        Ok((0x2c8f..0x2c8f + 0x898)
            .contains(&ptr)
            .then_some(u32::from(ptr)))
    }

    /// Reads the current step record `(step_id, action)`, if a program is loaded.
    async fn read_current_step(&mut self) -> Result<Option<(u16, u8)>, P::Error> {
        // Each record starts with a 16-bit step ID (0xffff = end of program),
        // followed by the action number.
        let Some(ptr) = self.read_step_pointer().await? else {
            return Ok(None);
        };
        let step: [u8; 3] = self.intf.read_memory(ptr).await?;

        Ok(Some((u16::from_le_bytes([step[0], step[1]]), step[2])))
    }

    /// Queries the ID of the current program step (0 if no program is loaded).
    pub async fn query_program_step(&mut self) -> Result<u16, P::Error> {
        Ok(self.read_current_step().await?.map_or(0, |(id, _)| id))
    }

    /// Queries the program phase.
    pub async fn query_program_phase(&mut self) -> Result<ProgramPhase, P::Error> {
        if self.query_operating_state().await? != OperatingState::Running {
            return Ok(ProgramPhase::Finish);
        }

        let Some((id, action)) = self.read_current_step().await? else {
            return Ok(ProgramPhase::Finish);
        };
        let phase_code = ACTION_PHASE_CODES.get(usize::from(action)).copied();

        Ok(ProgramPhase::from_step(id, phase_code))
    }

    /// Queries the soil level determined in the main wash of a sensor program.
    ///
    /// The main-wash decision step (action 35, step 2825) stores the level in decision
    /// variable 3 (0x124d: pending flag, 0x124e: level). The variables are cleared when a
    /// program starts or ends.
    pub async fn query_soil_level(&mut self) -> Result<SoilLevel, P::Error> {
        let [pending, level]: [u8; 2] = self.intf.read_memory(0x124d).await?;

        if pending != 0x00 {
            return Ok(SoilLevel::None);
        }

        Ok(SoilLevel::from_level(level))
    }

    /// Queries the action number of the current program step (0 if no program is loaded).
    pub async fn query_program_action(&mut self) -> Result<u8, P::Error> {
        Ok(self
            .read_current_step()
            .await?
            .map_or(0, |(_, action)| action))
    }

    /// Queries a short description of what the current program step does, e.g. `Heating`.
    ///
    /// Derived from the phase code group of the step's action. Returns `None` while no
    /// program is running (the step pointer then rests on the first step of the program).
    pub async fn query_program_activity(&mut self) -> Result<&'static str, P::Error> {
        if self.query_operating_state().await? != OperatingState::Running {
            return Ok("None");
        }

        let Some((_, action)) = self.read_current_step().await? else {
            return Ok("None");
        };

        Ok(ACTION_PHASE_CODES
            .get(usize::from(action))
            .map_or("Other", |&code| Self::describe_phase_code(code)))
    }

    /// Describes the phase code group of a program action.
    fn describe_phase_code(code: u16) -> &'static str {
        match code {
            500 => "Program setup",
            1000..=2999 => "Evaluating",
            10000..=10999 => "Water inlet",
            15000..=15999 => "Circulation",
            20000..=20999 => "Heating",
            25000 => "Detergent dosing",
            25100 => "Rinse aid dosing",
            30000..=30999 | 45000..=45999 => "Draining",
            35000..=35999 => "Drying",
            40000..=40999 => "Softener regeneration",
            55000..=55999 => "Waiting",
            60000..=62999 => "Sensor check",
            63000..=63999 => "Service test",
            _ => "Other",
        }
    }

    /// Queries the phase code of the current program action (0 if no program is loaded).
    pub async fn query_program_phase_code(&mut self) -> Result<u16, P::Error> {
        let Some((_, action)) = self.read_current_step().await? else {
            return Ok(0);
        };

        ACTION_PHASE_CODES
            .get(usize::from(action))
            .copied()
            .ok_or(Error::UnexpectedMemoryValue)
    }

    /// Queries the remaining program time, as shown on the display.
    pub async fn query_remaining_time(&mut self) -> Result<Duration, P::Error> {
        // Stored in units of 0.1 s.
        let time: u32 = self.intf.read_memory(0x3dd5).await?;

        Ok(Self::to_display_minutes(time))
    }

    /// Queries the total program time estimated when the program was selected.
    pub async fn query_total_program_time(&mut self) -> Result<Duration, P::Error> {
        let time: u32 = self.intf.read_memory(0x3dcd).await?;

        Ok(Self::to_display_minutes(time))
    }

    /// Converts a time in units of 0.1 s to whole minutes, rounded up like the display
    /// (`ui_on_remaining_time`: minutes = (t + 599) / 600).
    fn to_display_minutes(tenths: u32) -> Duration {
        Duration::from_secs(u64::from(tenths).div_ceil(600) * 60)
    }

    /// Queries whether the Turbo option is enabled.
    ///
    /// Turbo and Kombi-Tab (Multi-Tab) are switched with the Turbo/Kombi-Tab key,
    /// which cycles through off, Turbo, Turbo + Kombi-Tab and Kombi-Tab.
    pub async fn query_turbo_enabled(&mut self) -> Result<bool, P::Error> {
        // Setting 0x16 is bit 2 of 0x28ae. With Turbo, a wash temperature is raised
        // by a configured amount and the step time is shortened.
        let flags: u8 = self.intf.read_memory(0x28ae).await?;

        Ok((flags & 0x04) != 0x00)
    }

    /// Queries whether the Kombi-Tab (Multi-Tab) option is enabled.
    ///
    /// With Kombi-Tab, rinse aid dosing and the rinse aid lamp are disabled.
    pub async fn query_multi_tab_enabled(&mut self) -> Result<bool, P::Error> {
        // Setting 0x32: 0 = off, 1 or 2 = on (the variant depends on setting 0x27,
        // probably 2-in-1 / 3-in-1 tablets).
        let tab: u8 = self.intf.read_memory(0x289f).await?;

        Ok(tab != 0x00)
    }

    /// Queries the delay start time selected on the delay screen.
    ///
    /// The delay is set with the delay key in steps of 30 minutes up to 10 hours,
    /// then in steps of 1 hour up to 23 hours.
    pub async fn query_delay_setting(&mut self) -> Result<Duration, P::Error> {
        // Minutes at 0x1409, hours at 0x140a
        let [minutes, hours]: [u8; 2] = self.intf.read_memory(0x1409).await?;

        Ok(Duration::from_secs(
            u64::from(hours) * 3600 + u64::from(minutes) * 60,
        ))
    }

    /// Queries the remaining delay start time.
    ///
    /// Returns zero unless a delayed start is pending.
    pub async fn query_delay_remaining(&mut self) -> Result<Duration, P::Error> {
        // The user interface task counts this down once per second (timer 0x12c5)
        // and sends the start command when it reaches zero.
        if self.query_operating_state().await? != OperatingState::DelayStart {
            return Ok(Duration::ZERO);
        }

        let secs: u32 = self.intf.read_memory(0x1412).await?;

        Ok(Duration::from_secs(u64::from(secs)))
    }

    /// Queries whether the salt reservoir is reported empty.
    pub async fn query_salt_empty(&mut self) -> Result<bool, P::Error> {
        // Status 111, set by the salt monitor when the salt reed switch stays closed.
        // The salt lamp is only lit if the water hardness setting is above 4 °dH.
        let empty: u8 = self.intf.read_memory(0x1405).await?;

        Ok(empty != 0x00)
    }

    /// Queries whether the rinse aid reservoir is reported empty.
    pub async fn query_rinse_aid_empty(&mut self) -> Result<bool, P::Error> {
        // Status 110, set by the rinse aid monitor when the reed switch stays closed.
        // The rinse aid lamp is suppressed with Kombi-Tab or a rinse aid amount of 0.
        let empty: u8 = self.intf.read_memory(0x1441).await?;

        Ok(empty != 0x00)
    }

    /// Queries whether closing the door will start the selected program
    /// (or the delay countdown, when the delay screen is shown).
    pub async fn query_start_on_door_close(&mut self) -> Result<bool, P::Error> {
        // Set when the door is opened; the next door close then sends the start command.
        let armed: u8 = self.intf.read_memory(0x140d).await?;

        Ok(armed != 0x00)
    }

    /// Queries the currently active actuators.
    pub async fn query_active_actuators(&mut self) -> Result<Actuator, P::Error> {
        // The program actions set bits in 0x4558/0x4559. The output routine writes them to the
        // port pins and keeps a copy of the applied value at 0x456e/0x456f.
        let actuators: u16 = self.intf.read_memory(0x4558).await?;

        Ok(Actuator::from_bits_truncate(actuators))
    }

    /// Queries which control panel lamps are lit.
    pub async fn query_active_lamps(&mut self) -> Result<Lamp, P::Error> {
        // Lamp images (0x1852..0x1854), checked lamp by lamp on the machine.
        // Program lamps 1-4 are lit when their bit is clear, all others when it is set.
        let [img2, img3, img4]: [u8; 3] = self.intf.read_memory(0x1852).await?;
        let mut lamps = Lamp::empty();

        lamps.set(Lamp::Program1, img4 & 0x01 == 0x00);
        lamps.set(Lamp::Program2, img4 & 0x02 == 0x00);
        lamps.set(Lamp::Program3, img4 & 0x04 == 0x00);
        lamps.set(Lamp::Program4, img4 & 0x08 == 0x00);
        lamps.set(Lamp::Program5, img4 & 0x20 != 0x00);
        lamps.set(Lamp::Program6, img4 & 0x40 != 0x00);
        lamps.set(Lamp::On, img4 & 0x10 != 0x00);
        lamps.set(Lamp::DelayStart, img3 & 0x01 != 0x00);
        lamps.set(Lamp::Turbo, img3 & 0x02 != 0x00);
        lamps.set(Lamp::KombiTab, img3 & 0x04 != 0x00);
        lamps.set(Lamp::InletDrain, img2 & 0x10 != 0x00);
        lamps.set(Lamp::RinseAid, img2 & 0x20 != 0x00);

        Ok(lamps)
    }

    /// Queries which switches are currently closed.
    pub async fn query_closed_switches(&mut self) -> Result<Switch, P::Error> {
        // The Monitor task (task 3) continuously packs the debounced door and float states
        // and the raw port inputs into this byte for the service tool.
        Ok(Switch::from_bits_truncate(
            self.intf.read_memory(0x18a0).await?,
        ))
    }

    /// Queries the water used since the last softener regeneration, in millilitres.
    ///
    /// At the end of every water inlet, the firmware adds the filled amount (measured by the
    /// flow meter, or the step's target if the meter counted less) to the softener's water
    /// counter at 0x3dfa, in units of 10 ml. The counter is reset when the softener has been
    /// regenerated, so it only increases between regenerations.
    pub async fn query_water_used(&mut self) -> Result<u32, P::Error> {
        let used: u16 = self.intf.read_memory(0x3dfa).await?;

        Ok(u32::from(used) * 10)
    }

    /// Queries the mains voltage in `V`, as measured by the power-fail monitor.
    ///
    /// Task 1 takes `0x3ff` minus the lowest ADC sample over a 45 ms window (0x42e0),
    /// scales it with the calibration at 0x0778/0x077a (`(level * 29 + 435) / 10`, in 0.1 V)
    /// and filters it into 0x42da. Levels below `0x241` (about 172 V) count as a power failure.
    pub async fn query_mains_voltage(&mut self) -> Result<u16, P::Error> {
        let voltage: u16 = self.intf.read_memory(0x42da).await?;

        Ok(voltage.saturating_add(5) / 10)
    }

    /// Queries the water temperature and the target of the current heating step, in °C.
    ///
    /// The firmware converts the filtered NTC value every 100 ms with a piecewise linear
    /// table (flash 0xcb314: ADC 87 = 10 °C, 247 = 40 °C, 403 = 60 °C, 703 = 100 °C) and
    /// stores the result at 0x231f in units of 0.1 °C. Both values are rounded to whole
    /// degrees; the target is 0 when the current step does not heat.
    pub async fn query_temperature(&mut self) -> Result<(u8, u8), P::Error> {
        let temp: u16 = self.intf.read_memory(0x231f).await?;
        let target = self.query_target_temperature().await?;

        Ok((Self::to_whole_degrees(temp), target))
    }

    /// Queries the target temperature of the current program step, in °C.
    ///
    /// Only the heating actions have a target, stored in their step parameters in units of
    /// 0.1 °C: action 6 at offset 2, action 7 at 0x0d, action 8 at 0x12 and action 10
    /// (rinse aid dosing with heating) at 3. Returns 0 for all other steps and for targets
    /// below 5 °C. Actions 7 and 8 are not used by any program of this firmware.
    pub async fn query_target_temperature(&mut self) -> Result<u8, P::Error> {
        // Step record: u16 ID, u8 action, u16 next record, then the parameters
        let Some(ptr) = self.read_step_pointer().await? else {
            return Ok(0);
        };
        let step: [u8; 25] = self.intf.read_memory(ptr).await?;
        let offset = match step[2] {
            6 => 2,
            7 => 0x0d,
            8 => 0x12,
            10 => 3,
            _ => return Ok(0),
        };
        let idx = 5 + offset;
        let target = u16::from_le_bytes([step[idx], step[idx + 1]]);

        // Some programs use action 10 with a target of 1.0 °C, i.e. without heating
        if target < 50 {
            return Ok(0);
        }

        Ok(Self::to_whole_degrees(target))
    }

    /// Converts a temperature in units of 0.1 °C to whole degrees (rounded).
    fn to_whole_degrees(tenths: u16) -> u8 {
        u8::try_from(tenths.saturating_add(5) / 10).unwrap_or(u8::MAX)
    }

    /// Queries all faults in the fault memory, e.g. `F11, F40 (active)`.
    ///
    /// Faults of the current run are marked as active. Returns `None` if the memory is empty.
    pub async fn query_stored_faults(&mut self) -> Result<String, P::Error> {
        let active: [u8; 6] = self.intf.read_memory(0x1e84).await?;
        let stored: [u8; 6] = self.intf.read_memory(0x1e7e).await?;
        let is_set = |mask: &[u8; 6], code: FaultCode| {
            code.indices().iter().any(|&idx| {
                let bit = usize::from(idx - 1);
                (mask[bit / 8] & (1 << (bit % 8))) != 0x00
            })
        };
        let mut faults = Vec::new();

        for code in (0..=u8::MAX).filter_map(FaultCode::from_repr) {
            if is_set(&active, code) {
                faults.push(format!("F{} (active)", code as u8));
            } else if is_set(&stored, code) {
                faults.push(format!("F{}", code as u8));
            }
        }

        if faults.is_empty() {
            Ok("None".to_string())
        } else {
            Ok(faults.join(", "))
        }
    }

    /// Queries whether the door is open.
    pub async fn query_door_open(&mut self) -> Result<bool, P::Error> {
        // Debounced door switch: 0 = not yet known, 1 = closed, 2 = open
        let state: u8 = self.intf.read_memory(0x2bd2).await?;

        Ok(state == 0x02)
    }

    /// Queries whether the circulation pump is running.
    ///
    /// Without configuration option 0x0008 (as on this unit) the pump is switched by relay
    /// bit 0x10 of 0x4559 and runs at a fixed speed. With the option, a pump controller on
    /// the M-Bus reports its state at 0x455a.
    pub async fn query_circulation_pump_running(&mut self) -> Result<bool, P::Error> {
        if self.option_enabled(0x0008).await? {
            let state: u8 = self.intf.read_memory(0x455a).await?;

            Ok(matches!(state, 0x01 | 0x02))
        } else {
            let relays: u8 = self.intf.read_memory(0x4559).await?;

            Ok(relays & 0x10 != 0x00)
        }
    }

    /// Queries how much of the softener's capacity is left until the next regeneration,
    /// in percent.
    ///
    /// Mirrors the firmware's check (`softener_check_capacity`): the capacity is taken from
    /// the table at 0x1cfc (one entry per °dH, up to 70) by the water hardness at 0x0758
    /// (0.1 °dH). With the sensor softener (option 0x0100) it is scaled by the factor at
    /// 0x1cb4, unless the sensor node is in state 'F' or 'G'; without it, the capacity is
    /// doubled until the first regeneration. The water drawn since the last regeneration is
    /// counted at 0x3dfa.
    pub async fn query_softener_capacity_left(&mut self) -> Result<u8, P::Error> {
        let hardness: u16 = self.intf.read_memory(0x0758).await?;
        let idx = u32::from((hardness / 10).min(70));
        let mut capacity = u32::from(self.intf.read_memory::<u16, 2>(0x1cfc + 2 * idx).await?);

        if self.option_enabled(0x0100).await? {
            let node_state: u8 = self.intf.read_memory(0x074d).await?;

            if !matches!(node_state, b'F' | b'G') {
                let factor: u8 = self.intf.read_memory(0x1cb4).await?;

                capacity = capacity * u32::from(factor) / 100;
            }
        } else if self.intf.read_memory::<u8, 1>(0x2c59).await? == 0x00 {
            capacity *= 2;
        }

        let capacity = capacity.min(0xffff);
        let used = u32::from(self.intf.read_memory::<u16, 2>(0x3dfa).await?);

        if capacity == 0 || used >= capacity {
            return Ok(0);
        }

        Ok(u8::try_from((capacity - used) * 100 / capacity).unwrap_or(100))
    }

    /// Queries whether a softener regeneration is due (bit 1 of 0x2c45, set when the water
    /// drawn reaches the softener capacity).
    pub async fn query_regeneration_due(&mut self) -> Result<bool, P::Error> {
        let flags: u8 = self.intf.read_memory(0x2c45).await?;

        Ok(flags & 0x02 != 0x00)
    }

    /// Queries the measured mains frequency in `Hz`.
    ///
    /// Task 1 samples the mains on AD7 every 200 µs and counts the samples between two falling
    /// crossings (`5000 / samples`, whole Hz, 0 if no full period was seen). The value at 0x230a
    /// is refreshed on every pass. At power-up, three readings in a row within 45-54 or 55-64 Hz
    /// select 50 or 60 Hz; 20 failed readings raise F42.
    pub async fn query_mains_frequency(&mut self) -> Result<u8, P::Error> {
        Ok(self.intf.read_memory(0x230a).await?)
    }

    /// Queries the latest turbidity reading, in percent of light lost (0 = as clear as at
    /// calibration).
    ///
    /// While the sensor monitors the wash water, the firmware smooths the light reading and
    /// stores the loss against the calibrated level (778 ADC counts) at 0x3f8c. Sensor Wash
    /// and Sensor Wash Gentle use it to keep or drain the pre-rinse water and to set the main-wash temperature
    /// and duration. The value stays until the next measurement starts, which clears it.
    pub async fn query_turbidity(&mut self) -> Result<u8, P::Error> {
        let loss: u16 = self.intf.read_memory(0x3f8c).await?;

        Ok(u8::try_from(u32::from(loss.min(778)) * 100 / 778).unwrap_or(100))
    }

    /// Checks a configuration option bit (options word at 0x457e, low word first).
    async fn option_enabled(&mut self, mask: u32) -> Result<bool, P::Error> {
        let options: u32 = self.intf.read_memory(0x457e).await?;

        Ok(options & mask == mask)
    }
}

#[async_trait::async_trait(?Send)]
impl<P: Read + Write> Device<P> for Dishwasher<P> {
    async fn connect(port: P) -> Result<Self, P::Error> {
        let mut intf = Interface::new(port);
        let id = intf.query_software_id().await?;

        match id {
            compatible_software_ids!() => Self::initialize(intf, id).await,
            _ => Err(Error::UnknownSoftwareId(id)),
        }
    }

    fn interface(&mut self) -> &mut Interface<P> {
        &mut self.intf
    }

    fn software_id(&self) -> u16 {
        self.software_id
    }

    fn kind(&self) -> DeviceKind {
        DeviceKind::Dishwasher
    }

    fn properties(&self) -> &'static [Property] {
        PROPERTIES
    }

    fn actions(&self) -> &'static [Action] {
        &[]
    }

    async fn query_property(&mut self, prop: &Property) -> Result<Value, P::Error> {
        if prop.kind == PropertyKind::Fault {
            let code = prop
                .id
                .strip_prefix("fault_f")
                .and_then(|num| num.parse().ok())
                .and_then(FaultCode::from_repr)
                .ok_or(Error::UnknownProperty)?;

            return Ok(self.query_fault(code).await?.into());
        }

        match *prop {
            // General
            PROP_MANUFACTURING_DATE => Ok(self.query_manufacturing_date().await?.into()),
            PROP_OPERATING_TIME => Ok(self.query_operating_time().await?.into()),
            PROP_END_SIGNAL_ENABLED => Ok(self.query_end_signal_enabled().await?.into()),
            PROP_WATER_HARDNESS => Ok(self.query_water_hardness().await?.into()),
            PROP_RINSE_AID_AMOUNT => Ok(self.query_rinse_aid_amount().await?.into()),
            PROP_AUTOMATIC_ADJUSTMENT => Ok(self.query_automatic_adjustment().await?.into()),
            // Operation
            PROP_OPERATING_STATE => Ok(self.query_operating_state().await?.to_string().into()),
            PROP_SELECTED_PROGRAM => Ok(self.query_selected_program().await?.to_string().into()),
            PROP_PROGRAM_OPTIONS => Ok(self.query_program_options().await?.into()),
            PROP_TURBO_ENABLED => Ok(self.query_turbo_enabled().await?.into()),
            PROP_MULTI_TAB_ENABLED => Ok(self.query_multi_tab_enabled().await?.into()),
            PROP_PROGRAM_STEP => Ok(self.query_program_step().await?.into()),
            PROP_PROGRAM_ACTION => Ok(self.query_program_activity().await?.to_string().into()),
            PROP_PROGRAM_PHASE => Ok(self.query_program_phase().await?.to_string().into()),
            PROP_SOIL_LEVEL => Ok(self.query_soil_level().await?.to_string().into()),
            PROP_PROGRAM_PHASE_CODE => Ok(self.query_program_phase_code().await?.into()),
            PROP_REMAINING_TIME => Ok(self.query_remaining_time().await?.into()),
            PROP_TOTAL_PROGRAM_TIME => Ok(self.query_total_program_time().await?.into()),
            PROP_DELAY_SETTING => Ok(self.query_delay_setting().await?.into()),
            PROP_DELAY_REMAINING => Ok(self.query_delay_remaining().await?.into()),
            PROP_START_ON_DOOR_CLOSE => Ok(self.query_start_on_door_close().await?.into()),
            PROP_SALT_EMPTY => Ok(self.query_salt_empty().await?.into()),
            PROP_RINSE_AID_EMPTY => Ok(self.query_rinse_aid_empty().await?.into()),
            PROP_LAST_FAULT => Ok(match self.query_last_fault().await? {
                Some(code) => code.to_string().into(),
                None => "None".to_string().into(),
            }),
            PROP_TARGET_TEMPERATURE => Ok(self.query_target_temperature().await?.into()),
            PROP_STORED_FAULTS => Ok(self.query_stored_faults().await?.into()),
            // Input/output
            PROP_TEMPERATURE => Ok(self.query_temperature().await?.into()),
            PROP_DOOR_OPEN => Ok(self.query_door_open().await?.into()),
            PROP_CIRCULATION_PUMP_RUNNING => {
                Ok(self.query_circulation_pump_running().await?.into())
            }
            PROP_SOFTENER_CAPACITY_LEFT => Ok(self.query_softener_capacity_left().await?.into()),
            PROP_REGENERATION_DUE => Ok(self.query_regeneration_due().await?.into()),
            PROP_TURBIDITY => Ok(self.query_turbidity().await?.into()),
            PROP_ACTIVE_ACTUATORS => Ok(self.query_active_actuators().await?.to_string().into()),
            PROP_CLOSED_SWITCHES => Ok(self.query_closed_switches().await?.to_string().into()),
            PROP_ACTIVE_LAMPS => Ok(self.query_active_lamps().await?.to_string().into()),
            PROP_WATER_USED => Ok(self.query_water_used().await?.into()),
            PROP_MAINS_VOLTAGE => Ok(self.query_mains_voltage().await?.into()),
            PROP_MAINS_FREQUENCY => Ok(self.query_mains_frequency().await?.into()),
            _ => Err(Error::UnknownProperty),
        }
    }

    async fn trigger_action(
        &mut self,
        _action: &Action,
        _param: Option<&str>,
    ) -> Result<(), P::Error> {
        Err(Error::UnknownAction)
    }
}

impl<P> private::Sealed for Dishwasher<P> {}
