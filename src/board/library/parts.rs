//! Real parts, by their makers' numbers. Everything here was read in the
//! datasheet named beside the part; what the datasheet did not say is left out.
use super::{Symbol, lands::plain, symbols};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Real {
    pub number: &'static str,
    pub maker: &'static str,
    /// What it is, in a few words.
    pub label: &'static str,
    /// A kind from `symbols`, or empty when it has pins of its own.
    #[serde(skip)]
    kind: &'static str,
    /// Names of its pins in the order of their numbers, as `symbols::read_pins`.
    #[serde(skip)]
    pins: &'static str,
    /// What stands beside it on the diagram.
    pub value: &'static str,
    pub footprint: &'static str,
    /// What it stands: volts, amps, and watts in still air on a small board.
    /// `theta_ja` is in °C/W and `max_temp`, of the chip itself, in °C.
    #[serde(skip)]
    ratings: &'static [(&'static str, &'static str)],
    /// The datasheet.
    pub source: &'static str,
}
impl Real {
    pub fn kind(&self) -> String {
        if self.pins.is_empty() {
            self.kind.into()
        } else {
            self.number.to_lowercase()
        }
    }
    /// To keep with the part in the design.
    pub fn fields(&self) -> std::collections::BTreeMap<String, String> {
        let known = [
            ("maker", self.maker),
            ("number", self.number),
            ("source", self.source),
        ];
        (known.iter().chain(self.ratings))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }
    fn symbol(&self) -> Option<Symbol> {
        if self.pins.is_empty() {
            return symbols::find(self.kind);
        }
        let label = format!("{}, {}", self.number, self.label);
        Some(symbols::named(
            &self.kind(),
            &label,
            self.pins,
            vec![self.footprint.into()],
        ))
    }
}

/// How a real part with pins of its own is drawn, by its number.
pub(super) fn symbol(kind: &str) -> Option<Symbol> {
    let k = plain(kind);
    PARTS.iter().find(|p| plain(p.number) == k)?.symbol()
}
/// The kinds that only one real part has.
pub(super) fn kinds() -> impl Iterator<Item = String> {
    PARTS.iter().filter(|p| !p.pins.is_empty()).map(Real::kind)
}

const ESP32: &str = "https://www.espressif.com/sites/default/files/documentation/esp32-wroom-32e_esp32-wroom-32ue_datasheet_en.pdf";
const ESP32_S3: &str = "https://www.espressif.com/sites/default/files/documentation/esp32-s3-wroom-1_wroom-1u_datasheet_en.pdf";
const ESP32_C3: &str = "https://www.espressif.com/sites/default/files/documentation/esp32-c3-wroom-02_datasheet_en.pdf";
const RP2040: &str = "https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf";
const PICO: &str = "https://datasheets.raspberrypi.com/pico/pico-datasheet.pdf";
const ATMEGA: &str = "https://ww1.microchip.com/downloads/aemDocuments/documents/MCU08/ProductDocuments/DataSheets/ATmega48A-PA-88A-PA-168A-PA-328-P-DS-DS40002061B.pdf";
const ATTINY: &str = "https://ww1.microchip.com/downloads/en/DeviceDoc/Atmel-2586-AVR-8-bit-Microcontroller-ATtiny25-ATtiny45-ATtiny85_Datasheet.pdf";
const STM32: &str = "https://www.st.com/resource/en/datasheet/stm32f103c8.pdf";
const NE555: &str = "https://www.ti.com/lit/ds/symlink/ne555.pdf";
const LM358: &str = "https://www.ti.com/lit/ds/symlink/lm358.pdf";
const LM393: &str = "https://www.ti.com/lit/ds/symlink/lm393.pdf";
const HC595: &str = "https://www.ti.com/lit/ds/symlink/sn74hc595.pdf";
const ULN2003: &str = "https://www.ti.com/lit/ds/symlink/uln2003a.pdf";

const HC595_PINS: &str =
    "<QB <QC <QD <QE <QF <QG <QH +GND <QH' >/SRCLR >SRCLK >RCLK >/OE >SER <QA +VCC";
const ULN_PINS: &str = ">1B >2B >3B >4B >5B >6B >7B +E COM ~7C ~6C ~5C ~4C ~3C ~2C ~1C";

#[rustfmt::skip]
pub const PARTS: &[Real] = &[
    // Brains and boards.
    Real { number: "ESP32-WROOM-32E", maker: "Espressif", label: "Wi-Fi and Bluetooth module", kind: "", value: "ESP32-WROOM-32E", footprint: "ESP32-WROOM-32E", source: ESP32,
        pins: "+GND +3V3 >EN >SENSOR_VP >SENSOR_VN >IO34 >IO35 *IO32 *IO33 *IO25 *IO26 *IO27 *IO14 *IO12 +GND *IO13 !NC !NC !NC !NC !NC !NC *IO15 *IO2 *IO0 *IO4 *IO16 *IO17 *IO5 *IO18 *IO19 !NC *IO21 *RXD0 *TXD0 *IO22 *IO23 +GND +GND",
        ratings: &[("supply", "3.0 V to 3.6 V"), ("supply_current", "0.5 A or more")] },
    Real { number: "ESP32-S3-WROOM-1", maker: "Espressif", label: "Wi-Fi and Bluetooth module with USB", kind: "", value: "ESP32-S3-WROOM-1", footprint: "ESP32-S3-WROOM-1", source: ESP32_S3,
        pins: "+GND +3V3 >EN *IO4 *IO5 *IO6 *IO7 *IO15 *IO16 *IO17 *IO18 *IO8 *IO19 *IO20 *IO3 *IO46 *IO9 *IO10 *IO11 *IO12 *IO13 *IO14 *IO21 *IO47 *IO48 *IO45 *IO0 *IO35 *IO36 *IO37 *IO38 *IO39 *IO40 *IO41 *IO42 *RXD0 *TXD0 *IO2 *IO1 +GND +GND",
        ratings: &[("supply", "3.0 V to 3.6 V")] },
    Real { number: "ESP32-C3-WROOM-02", maker: "Espressif", label: "Small Wi-Fi and Bluetooth module", kind: "", value: "ESP32-C3-WROOM-02", footprint: "ESP32-C3-WROOM-02", source: ESP32_C3,
        pins: "+3V3 >EN *IO4 *IO5 *IO6 *IO7 *IO8 *IO9 +GND *IO10 *RXD *TXD *IO18 *IO19 *IO3 *IO2 *IO1 *IO0 +GND",
        ratings: &[("supply", "3.0 V to 3.6 V")] },
    Real { number: "RP2040", maker: "Raspberry Pi", label: "Microcontroller", kind: "", value: "RP2040", footprint: "QFN-56", source: RP2040,
        pins: "+IOVDD *GPIO0 *GPIO1 *GPIO2 *GPIO3 *GPIO4 *GPIO5 *GPIO6 *GPIO7 +IOVDD *GPIO8 *GPIO9 *GPIO10 *GPIO11 *GPIO12 *GPIO13 *GPIO14 *GPIO15 >TESTEN >XIN <XOUT +IOVDD +DVDD >SWCLK *SWDIO >RUN *GPIO16 *GPIO17 *GPIO18 *GPIO19 *GPIO20 *GPIO21 +IOVDD *GPIO22 *GPIO23 *GPIO24 *GPIO25 *GPIO26/ADC0 *GPIO27/ADC1 *GPIO28/ADC2 *GPIO29/ADC3 +IOVDD +ADC_AVDD +VREG_VIN ^VREG_VOUT *USB_DM *USB_DP +USB_VDD +IOVDD +DVDD *QSPI_SD3 <QSPI_SCLK *QSPI_SD0 *QSPI_SD2 *QSPI_SD1 *QSPI_SS_N +GND",
        ratings: &[("supply", "1.8 V to 3.3 V, and 1.1 V for DVDD")] },
    Real { number: "Raspberry Pi Pico", maker: "Raspberry Pi", label: "Microcontroller board, on pins", kind: "", value: "Pico", footprint: "Raspberry Pi Pico", source: PICO,
        pins: "*GP0 *GP1 +GND *GP2 *GP3 *GP4 *GP5 +GND *GP6 *GP7 *GP8 *GP9 +GND *GP10 *GP11 *GP12 *GP13 +GND *GP14 *GP15 *GP16 *GP17 +GND *GP18 *GP19 *GP20 *GP21 +GND *GP22 >RUN *GP26 *GP27 +AGND *GP28 ADC_VREF ^3V3 >3V3_EN +GND +VSYS VBUS",
        ratings: &[("supply", "1.8 V to 5.5 V at VSYS")] },
    Real { number: "ATMEGA328P-PU", maker: "Microchip", label: "Microcontroller, with legs", kind: "", value: "ATmega328P", footprint: "DIP-28", source: ATMEGA,
        pins: "*PC6/RESET *PD0 *PD1 *PD2 *PD3 *PD4 +VCC +GND *PB6 *PB7 *PD5 *PD6 *PD7 *PB0 *PB1 *PB2 *PB3 *PB4 *PB5 +AVCC AREF +GND *PC0 *PC1 *PC2 *PC3 *PC4 *PC5",
        ratings: &[("supply", "1.8 V to 5.5 V")] },
    Real { number: "ATMEGA328P-AU", maker: "Microchip", label: "Microcontroller", kind: "", value: "ATmega328P", footprint: "TQFP-32", source: ATMEGA,
        pins: "*PD3 *PD4 +GND +VCC +GND +VCC *PB6 *PB7 *PD5 *PD6 *PD7 *PB0 *PB1 *PB2 *PB3 *PB4 *PB5 +AVCC >ADC6 AREF +GND >ADC7 *PC0 *PC1 *PC2 *PC3 *PC4 *PC5 *PC6/RESET *PD0 *PD1 *PD2",
        ratings: &[("supply", "1.8 V to 5.5 V")] },
    Real { number: "ATTINY85-20PU", maker: "Microchip", label: "Small microcontroller, with legs", kind: "", value: "ATtiny85", footprint: "DIP-8", source: ATTINY,
        pins: "*PB5/RESET *PB3 *PB4 +GND *PB0 *PB1 *PB2 +VCC", ratings: &[] },
    Real { number: "STM32F103C8T6", maker: "STMicroelectronics", label: "Microcontroller, 72 MHz", kind: "", value: "STM32F103C8", footprint: "LQFP-48", source: STM32,
        pins: "+VBAT *PC13 *PC14 *PC15 *PD0/OSC_IN *PD1/OSC_OUT *NRST +VSSA +VDDA *PA0 *PA1 *PA2 *PA3 *PA4 *PA5 *PA6 *PA7 *PB0 *PB1 *PB2 *PB10 *PB11 +VSS +VDD *PB12 *PB13 *PB14 *PB15 *PA8 *PA9 *PA10 *PA11 *PA12 *PA13 +VSS +VDD *PA14 *PA15 *PB3 *PB4 *PB5 *PB6 *PB7 >BOOT0 *PB8 *PB9 +VSS +VDD",
        ratings: &[("supply", "2.0 V to 3.6 V")] },
    // Power.
    Real { number: "LM7805CT/NOPB", maker: "Texas Instruments", label: "5 V regulator", kind: "regulator", pins: "", value: "LM7805", footprint: "TO-220", source: "https://www.ti.com/lit/ds/symlink/lm7800.pdf",
        ratings: &[("current", "1.5 A"), ("output", "5 V")] },
    Real { number: "L7805CV", maker: "STMicroelectronics", label: "5 V regulator", kind: "regulator", pins: "", value: "L7805", footprint: "TO-220", source: "https://www.st.com/resource/en/datasheet/l78.pdf",
        ratings: &[("output", "5 V"), ("input", "up to 35 V"), ("theta_ja", "50"), ("max_temp", "125")] },
    Real { number: "AMS1117-3.3", maker: "Advanced Monolithic Systems", label: "3.3 V regulator", kind: "regulator_gov", pins: "", value: "AMS1117-3.3", footprint: "SOT-223", source: "http://www.advanced-monolithic.com/pdf/ds1117.pdf",
        ratings: &[("current", "1 A"), ("output", "3.3 V"), ("input", "up to 15 V"), ("dropout", "1.3 V"), ("theta_ja", "90"), ("max_temp", "125")] },
    Real { number: "AP2112K-3.3TRG1", maker: "Diodes Incorporated", label: "3.3 V regulator that can be switched off", kind: "regulator_en", pins: "", value: "AP2112K-3.3", footprint: "SOT-23-5", source: "https://www.diodes.com/assets/Datasheets/AP2112.pdf",
        ratings: &[("current", "0.6 A"), ("output", "3.3 V"), ("input", "2.5 V to 6 V"), ("theta_ja", "184")] },
    // Chips.
    Real { number: "NE555P", maker: "Texas Instruments", label: "Timer, with legs", kind: "timer_555", pins: "", value: "NE555", footprint: "DIP-8", source: NE555,
        ratings: &[("supply", "4.5 V to 16 V"), ("theta_ja", "98.5"), ("max_temp", "150")] },
    Real { number: "NE555DR", maker: "Texas Instruments", label: "Timer", kind: "timer_555", pins: "", value: "NE555", footprint: "SOIC-8", source: NE555,
        ratings: &[("supply", "4.5 V to 16 V"), ("theta_ja", "125.4"), ("max_temp", "150")] },
    Real { number: "LM358P", maker: "Texas Instruments", label: "Two op-amps, with legs", kind: "opamp_dual", pins: "", value: "LM358", footprint: "DIP-8", source: LM358,
        ratings: &[("supply", "up to 32 V"), ("theta_ja", "80.9"), ("max_temp", "150")] },
    Real { number: "LM358DR", maker: "Texas Instruments", label: "Two op-amps", kind: "opamp_dual", pins: "", value: "LM358", footprint: "SOIC-8", source: LM358,
        ratings: &[("supply", "up to 32 V"), ("theta_ja", "124.7"), ("max_temp", "150")] },
    Real { number: "MCP6001T-I/OT", maker: "Microchip", label: "Small op-amp, 1 MHz", kind: "opamp", pins: "", value: "MCP6001", footprint: "SOT-23-5", source: "https://ww1.microchip.com/downloads/en/DeviceDoc/MCP6001-1R-1U-2-4-1-MHz-Low-Power-Op-Amp-DS20001733L.pdf",
        ratings: &[("supply", "1.8 V to 6 V")] },
    Real { number: "LM393P", maker: "Texas Instruments", label: "Two comparators, with legs", kind: "comparator_dual", pins: "", value: "LM393", footprint: "DIP-8", source: LM393,
        ratings: &[("supply", "up to 36 V"), ("theta_ja", "114.9")] },
    Real { number: "LM393DR", maker: "Texas Instruments", label: "Two comparators", kind: "comparator_dual", pins: "", value: "LM393", footprint: "SOIC-8", source: LM393,
        ratings: &[("supply", "up to 36 V"), ("theta_ja", "148.5")] },
    Real { number: "SN74HC595N", maker: "Texas Instruments", label: "Shift register, 8 outputs, with legs", kind: "", pins: HC595_PINS, value: "74HC595", footprint: "DIP-16", source: HC595,
        ratings: &[("theta_ja", "67")] },
    Real { number: "SN74HC595DR", maker: "Texas Instruments", label: "Shift register, 8 outputs", kind: "", pins: HC595_PINS, value: "74HC595", footprint: "SOIC-16", source: HC595,
        ratings: &[("theta_ja", "73")] },
    Real { number: "ULN2003AN", maker: "Texas Instruments", label: "Seven switches for relays and motors, with legs", kind: "", pins: ULN_PINS, value: "ULN2003A", footprint: "DIP-16", source: ULN2003,
        ratings: &[("voltage", "50 V"), ("current", "0.5 A"), ("theta_ja", "66.7")] },
    Real { number: "ULN2003ADR", maker: "Texas Instruments", label: "Seven switches for relays and motors", kind: "", pins: ULN_PINS, value: "ULN2003A", footprint: "SOIC-16", source: ULN2003,
        ratings: &[("voltage", "50 V"), ("current", "0.5 A"), ("theta_ja", "88.6")] },
    Real { number: "24LC256-I/SN", maker: "Microchip", label: "Memory, 256 kbit, I2C", kind: "", pins: ">A0 >A1 >A2 +VSS ~SDA >SCL >WP +VCC", value: "24LC256", footprint: "SOIC-8", source: "https://ww1.microchip.com/downloads/en/DeviceDoc/21203M.pdf",
        ratings: &[("supply", "2.5 V to 5.5 V")] },
    Real { number: "W25Q32JVSNIQ", maker: "Winbond", label: "Flash memory, 32 Mbit", kind: "", pins: ">/CS *DO/IO1 *WP/IO2 +GND *DI/IO0 >CLK */HOLD/IO3 +VCC", value: "W25Q32JV", footprint: "SOIC-8", source: "https://www.winbond.com/resource-files/w25q32jv%20revg%2003272018%20plus.pdf",
        ratings: &[("supply", "2.7 V to 3.6 V")] },
    // Transistors.
    Real { number: "2N7002-7-F", maker: "Diodes Incorporated", label: "Small N-channel MOSFET", kind: "nmos", pins: "", value: "2N7002", footprint: "SOT-23", source: "https://www.diodes.com/assets/Datasheets/ds11303.pdf",
        ratings: &[("voltage", "60 V"), ("current", "0.21 A"), ("power", "0.37 W"), ("theta_ja", "348")] },
    Real { number: "BSS138", maker: "onsemi", label: "Small N-channel MOSFET for logic", kind: "nmos", pins: "", value: "BSS138", footprint: "SOT-23", source: "https://www.onsemi.com/download/data-sheet/pdf/bss138-d.pdf",
        ratings: &[("voltage", "50 V"), ("current", "0.22 A"), ("power", "0.36 W"), ("theta_ja", "350")] },
    Real { number: "AO3400A", maker: "Alpha & Omega Semiconductor", label: "N-channel MOSFET, 5.7 A", kind: "nmos", pins: "", value: "AO3400A", footprint: "SOT-23", source: "https://www.aosmd.com/sites/default/files/res/datasheets/AO3400A.pdf",
        ratings: &[("voltage", "30 V"), ("current", "5.7 A"), ("power", "1.4 W"), ("theta_ja", "125")] },
    Real { number: "IRLZ44NPbF", maker: "Infineon", label: "Strong N-channel MOSFET for logic", kind: "nmos_gds", pins: "", value: "IRLZ44N", footprint: "TO-220", source: "https://www.infineon.com/dgdl/irlz44npbf.pdf?fileId=5546d462533600a40153567217c32725",
        ratings: &[("voltage", "55 V"), ("current", "47 A"), ("theta_ja", "62"), ("max_temp", "175")] },
    Real { number: "BC547BG", maker: "onsemi", label: "NPN transistor, with legs", kind: "npn_cbe", pins: "", value: "BC547B", footprint: "TO-92", source: "https://www.onsemi.com/download/data-sheet/pdf/bc546-d.pdf",
        ratings: &[("voltage", "45 V"), ("current", "0.1 A"), ("power", "0.625 W"), ("theta_ja", "200"), ("max_temp", "150")] },
    Real { number: "BC847B-7-F", maker: "Diodes Incorporated", label: "NPN transistor", kind: "npn", pins: "", value: "BC847B", footprint: "SOT-23", source: "https://www.diodes.com/assets/Datasheets/ds11108.pdf",
        ratings: &[("voltage", "45 V"), ("current", "0.1 A"), ("power", "0.31 W"), ("theta_ja", "403"), ("max_temp", "150")] },
    Real { number: "MMBT3904-7-F", maker: "Diodes Incorporated", label: "NPN transistor", kind: "npn", pins: "", value: "MMBT3904", footprint: "SOT-23", source: "https://www.diodes.com/assets/Datasheets/ds30036.pdf",
        ratings: &[("voltage", "40 V"), ("current", "0.2 A"), ("power", "0.31 W"), ("theta_ja", "403")] },
    // Diodes and lights.
    Real { number: "1N4148-TAP", maker: "Vishay", label: "Small signal diode, with legs", kind: "diode", pins: "", value: "1N4148", footprint: "DO-35", source: "https://www.vishay.com/docs/81857/1n4148.pdf",
        ratings: &[("voltage", "100 V"), ("current", "0.3 A"), ("power", "0.44 W"), ("theta_ja", "350"), ("max_temp", "175")] },
    Real { number: "1N4148W-7-F", maker: "Diodes Incorporated", label: "Small signal diode", kind: "diode", pins: "", value: "1N4148W", footprint: "SOD-123", source: "https://www.diodes.com/assets/Datasheets/ds30086.pdf",
        ratings: &[("voltage", "100 V"), ("current", "0.3 A"), ("power", "0.4 W"), ("theta_ja", "315")] },
    Real { number: "1N4007", maker: "Vishay", label: "Rectifier diode, with legs", kind: "diode", pins: "", value: "1N4007", footprint: "DO-41", source: "https://www.vishay.com/docs/88503/1n4001.pdf",
        ratings: &[("voltage", "1000 V"), ("current", "1 A"), ("theta_ja", "50"), ("max_temp", "150")] },
    Real { number: "1N5819-E3/54", maker: "Vishay", label: "Schottky diode, with legs", kind: "schottky_diode", pins: "", value: "1N5819", footprint: "DO-41", source: "https://www.vishay.com/docs/88525/1n5817.pdf",
        ratings: &[("voltage", "40 V"), ("current", "1 A"), ("theta_ja", "50"), ("max_temp", "125")] },
    Real { number: "SS14", maker: "Vishay", label: "Schottky diode", kind: "schottky_diode", pins: "", value: "SS14", footprint: "SMA", source: "https://www.vishay.com/docs/88746/ss12.pdf",
        ratings: &[("voltage", "40 V"), ("current", "1 A"), ("theta_ja", "88")] },
    Real { number: "WS2812B", maker: "Worldsemi", label: "Colour LED set by data, NeoPixel", kind: "", pins: "+VDD <DOUT +VSS >DIN", value: "WS2812B", footprint: "LED 5050", source: "https://cdn-shop.adafruit.com/datasheets/WS2812B.pdf",
        ratings: &[("supply", "3.5 V to 5.3 V")] },
    // Connectors and holders.
    Real { number: "USB4105-GF-A", maker: "GCT", label: "USB-C socket, USB 2.0", kind: "usb_c", pins: "", value: "USB4105", footprint: "USB-C", source: "https://gct.co/files/drawings/usb4105.pdf",
        ratings: &[("current", "5 A"), ("voltage", "48 V")] },
    Real { number: "PJ-102AH", maker: "Same Sky", label: "Power socket, 2.0 mm pin", kind: "barrel_jack", pins: "", value: "PJ-102AH", footprint: "Barrel jack", source: "https://www.sameskydevices.com/product/resource/pj-102ah.pdf",
        ratings: &[("current", "5 A"), ("voltage", "24 V")] },
    Real { number: "3034", maker: "Keystone", label: "Holder for a CR2032 cell", kind: "battery", pins: "", value: "3V", footprint: "CR2032 holder", source: "https://www.keyelco.com/userAssets/file/M65p9.pdf", ratings: &[] },
];
