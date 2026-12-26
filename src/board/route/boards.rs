//! Made-up boards to place and route, from an LED to a microcontroller with
//! some sixty parts. They carry their own footprints, with the usual sizes.
use crate::board::library::{Footprint, Pad};
use crate::board::*;

fn smd(pin: impl ToString, at: P, size: P) -> Pad {
    Pad {
        pin: pin.to_string(),
        at,
        size,
        round: size[0].min(size[1]) * 0.25,
        ..Default::default()
    }
}

fn hole(pin: impl ToString, at: P, size: f64, drill: f64) -> Pad {
    Pad {
        pin: pin.to_string(),
        at,
        size: [size; 2],
        round: size / 2.0,
        drill,
        ..Default::default()
    }
}

fn foot(name: &str, pads: Vec<Pad>, court: P, height: f64) -> Footprint {
    let [x, y] = court.map(|v| v / 2.0);
    Footprint {
        name: name.into(),
        pads,
        court: vec![[-x, -y], [x, -y], [x, y], [-x, y]],
        body: [court[0] - 0.5, court[1] - 0.5, height],
        ..Default::default()
    }
}

/// Two rows of pads, numbered down the left and up the right.
fn dual(name: &str, n: usize, pitch: f64, across: f64, pad: P, court: P) -> Footprint {
    let half = n / 2;
    let y = |i: usize| (half - 1) as f64 * pitch / 2.0 - i as f64 * pitch;
    let left = (0..half).map(|i| smd(i + 1, [-across / 2.0, y(i)], pad));
    let right = (0..half).map(|i| smd(n - i, [across / 2.0, y(i)], pad));
    foot(name, left.chain(right).collect(), court, 1.5)
}

/// Four rows, numbered to the left all the way round from the top left.
fn quad(name: &str, n: usize, pitch: f64, across: f64, pad: P, court: f64) -> Footprint {
    let k = n / 4;
    let (a, off) = (across / 2.0, |i: usize| {
        (i as f64 - (k - 1) as f64 / 2.0) * pitch
    });
    let up = [pad[1], pad[0]];
    let mut pads = vec![];
    for i in 0..k {
        pads.push(smd(1 + i, [-a, -off(i)], pad));
        pads.push(smd(1 + k + i, [off(i), -a], up));
        pads.push(smd(1 + 2 * k + i, [a, off(i)], pad));
        pads.push(smd(1 + 3 * k + i, [-off(i), a], up));
    }
    foot(name, pads, [court; 2], 1.4)
}

fn row(name: &str, n: usize) -> Footprint {
    let x = |i: usize| (i as f64 - (n - 1) as f64 / 2.0) * 2.54;
    let pads = (0..n).map(|i| hole(i + 1, [x(i), 0.0], 1.7, 1.0)).collect();
    foot(name, pads, [n as f64 * 2.54 + 0.5, 3.0], 8.5)
}

fn feet() -> Vec<Footprint> {
    let two = |name: &str, x: f64, size: P, court: P| {
        let pads = vec![smd(1, [-x, 0.0], size), smd(2, [x, 0.0], size)];
        foot(name, pads, court, 0.8)
    };
    let mut usb: Vec<Pad> = (0..5)
        .map(|i| smd(i + 1, [(i as f64 - 2.0) * 0.65, 2.7], [0.4, 1.35]))
        .collect();
    usb.push(smd(6, [-3.0, 0.0], [1.5, 1.9]));
    usb.push(smd(6, [3.0, 0.0], [1.5, 1.9]));
    vec![
        two("0402", 0.5, [0.6, 0.6], [1.9, 1.0]),
        two("0603", 0.8, [0.9, 0.95], [3.0, 1.5]),
        two("0805", 0.95, [1.0, 1.4], [3.4, 2.0]),
        two("SMA", 2.0, [2.0, 1.8], [7.0, 3.5]),
        two("CP_6.3", 2.7, [3.5, 1.6], [9.4, 7.0]),
        two("Button", 3.9, [1.6, 1.4], [9.8, 6.5]),
        dual("SOIC-8", 8, 1.27, 4.95, [1.95, 0.6], [7.4, 5.4]),
        dual("SOT-23-6", 6, 0.95, 2.3, [1.1, 0.6], [4.1, 3.4]),
        dual("TSSOP-16", 16, 0.65, 5.7, [1.5, 0.4], [7.7, 5.5]),
        foot(
            "SOT-23",
            vec![
                smd(1, [-0.94, 0.95], [1.3, 0.6]),
                smd(2, [-0.94, -0.95], [1.3, 0.6]),
                smd(3, [0.94, 0.0], [1.3, 0.6]),
            ],
            [3.9, 3.4],
            1.1,
        ),
        foot(
            "SOT-223",
            vec![
                smd(1, [-3.15, 2.3], [2.0, 1.5]),
                smd(2, [-3.15, 0.0], [2.0, 1.5]),
                smd(3, [-3.15, -2.3], [2.0, 1.5]),
                smd(2, [3.15, 0.0], [2.0, 3.8]),
            ],
            [8.8, 7.2],
            1.7,
        ),
        foot(
            "Crystal_3225",
            vec![
                smd(1, [-1.1, -0.85], [1.4, 1.2]),
                smd(2, [1.1, -0.85], [1.4, 1.2]),
                smd(3, [1.1, 0.85], [1.4, 1.2]),
                smd(4, [-1.1, 0.85], [1.4, 1.2]),
            ],
            [4.2, 3.5],
            0.8,
        ),
        quad("LQFP-48", 48, 0.5, 8.325, [1.475, 0.3], 10.4),
        row("Header_1x02", 2),
        row("Header_1x04", 4),
        row("Header_1x05", 5),
        row("Header_1x08", 8),
        foot("USB_Micro-B", usb, [9.0, 7.5], 2.5),
        foot(
            "MountingHole_3.2",
            vec![Pad {
                pin: String::new(),
                size: [3.2; 2],
                round: 1.6,
                drill: 3.2,
                bare: true,
                ..Default::default()
            }],
            [6.4; 2],
            0.0,
        ),
    ]
}

/// A circuit from lines such as "R1 resistor 1k 0603: VCC LED", with the nets
/// in the order of the pins and "-" for a pin joined to nothing.
fn circuit(name: &str, lines: &str) -> Design {
    let mut d = Design {
        name: name.into(),
        footprints: feet(),
        ..Default::default()
    };
    for (i, l) in lines
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .enumerate()
    {
        let (what, pins) = l.split_once(':').unwrap();
        let w: Vec<_> = what.split_whitespace().collect();
        let id = i as u32 + 1;
        d.parts.push(Part {
            id,
            name: w[0].into(),
            kind: w[1].into(),
            value: w[2].into(),
            footprint: w[3].into(),
            ..Default::default()
        });
        for (k, net) in pins.split_whitespace().enumerate().filter(|n| n.1 != "-") {
            let n = d
                .nets
                .iter()
                .position(|n| n.name == net)
                .unwrap_or_else(|| {
                    d.nets.push(Net {
                        name: net.into(),
                        ..Default::default()
                    });
                    d.nets.len() - 1
                });
            d.nets[n].pins.push(Pin {
                part: id,
                pin: (k + 1).to_string(),
            });
        }
    }
    d
}

pub fn classed(mut d: Design, class: &str, track: f64, nets: &[&str]) -> Design {
    let c = Class {
        track: Some(track),
        ..Default::default()
    };
    d.rules.classes.insert(class.into(), c);
    for n in d
        .nets
        .iter_mut()
        .filter(|n| nets.contains(&n.name.as_str()))
    {
        n.class = class.into();
    }
    d
}

pub fn led() -> Design {
    circuit(
        "LED",
        "J1 connector 5V Header_1x02: VCC GND
         R1 resistor 1k 0603: VCC A
         D1 led red 0805: GND A",
    )
}

pub fn blinker() -> Design {
    let mut d = circuit(
        "555 blinker",
        "J1 connector 9V Header_1x02: VCC GND
         U1 timer NE555 SOIC-8: GND TRIG OUT VCC CTRL TRIG DIS VCC
         R1 resistor 10k 0603: VCC DIS
         R2 resistor 47k 0603: DIS TRIG
         R3 resistor 470 0603: OUT A
         C1 capacitor 10u 0805: TRIG GND
         C2 capacitor 10n 0603: CTRL GND
         C3 capacitor 100n 0603: VCC GND
         D1 led red 0805: GND A",
    );
    d.board.layers = 1;
    d
}

pub fn regulator() -> Design {
    let d = circuit(
        "3.3 V supply",
        "J1 connector 12V Header_1x02: IN GND
         D1 diode SS14 SMA: VIN IN
         C1 capacitor 47u CP_6.3: VIN GND
         C2 capacitor 100n 0603: VIN GND
         U1 regulator AMS1117-3.3 SOT-223: GND 3V3 VIN
         C3 capacitor 22u 0805: 3V3 GND
         C4 capacitor 100n 0603: 3V3 GND
         R1 resistor 1k 0603: 3V3 A
         D2 led green 0805: GND A
         R2 resistor 10k 0603: 3V3 SENSE
         R3 resistor 10k 0603: SENSE GND
         J2 connector 3V3 Header_1x04: 3V3 GND SENSE GND
         H1 hole M3 MountingHole_3.2:
         H2 hole M3 MountingHole_3.2:",
    );
    classed(d, "power", 0.8, &["IN", "VIN", "3V3", "GND"])
}

/// A 48 pin controller with 0.5 mm between its pins, a supply, USB, RS-485,
/// memory, a sensor, buttons, lights and four connectors.
pub fn controller() -> Design {
    let d = circuit(
        "Controller",
        "U1 mcu STM32F103C8 LQFP-48: 3V3 LED1 - - OSCI OSCO RST GND 3V3 BTN1 BTN2 TX2 RX2 CS SCK MISO MOSI AN1 AN2 BOOT1 SCL2 SDA2 GND 3V3 DE LED2 LED3 IO1 IO2 TX1 RX1 USBM USBP SWDIO GND 3V3 SWCLK IO3 IO4 IO5 IO6 SCL SDA BOOT0 IO7 IO8 GND 3V3
         C1 capacitor 100n 0402: 3V3 GND
         C2 capacitor 100n 0402: 3V3 GND
         C3 capacitor 100n 0402: 3V3 GND
         C4 capacitor 100n 0402: 3V3 GND
         C5 capacitor 4.7u 0603: 3V3 GND
         Y1 crystal 8M Crystal_3225: OSCI GND OSCO GND
         C6 capacitor 18p 0402: OSCI GND
         C7 capacitor 18p 0402: OSCO GND
         R1 resistor 10k 0402: 3V3 RST
         C8 capacitor 100n 0402: RST GND
         SW1 button reset Button: RST GND
         R2 resistor 10k 0402: BOOT0 GND
         R3 resistor 10k 0402: BOOT1 GND
         J1 connector USB USB_Micro-B: VBUS DM DP - GND GND
         R4 resistor 22 0402: DM USBM
         R5 resistor 22 0402: DP USBP
         R6 resistor 1.5k 0402: 3V3 USBP
         D1 diode SS14 SMA: VIN VBUS
         U2 regulator AMS1117-3.3 SOT-223: GND 3V3 VIN
         C9 capacitor 10u 0805: VIN GND
         C10 capacitor 22u 0805: 3V3 GND
         C11 capacitor 100n 0402: VIN GND
         R7 resistor 1k 0402: 3V3 PWR
         D2 led green 0603: GND PWR
         U3 flash W25Q32 SOIC-8: CS MISO WP GND MOSI SCK HOLD 3V3
         C12 capacitor 100n 0402: 3V3 GND
         R8 resistor 10k 0402: 3V3 WP
         R9 resistor 10k 0402: 3V3 HOLD
         R10 resistor 10k 0402: 3V3 CS
         U4 transceiver SP3485 SOIC-8: RX2 DE DE TX2 GND BUSA BUSB 3V3
         C13 capacitor 100n 0402: 3V3 GND
         R11 resistor 120 0805: BUSA BUSB
         R12 resistor 560 0402: 3V3 BUSA
         R13 resistor 560 0402: BUSB GND
         J2 connector RS485 Header_1x04: BUSA BUSB GND VIN
         U5 sensor TMP SOT-23-6: SDA GND ALERT 3V3 SCL GND
         C14 capacitor 100n 0402: 3V3 GND
         R14 resistor 4.7k 0402: 3V3 SCL
         R15 resistor 4.7k 0402: 3V3 SDA
         R16 resistor 10k 0402: 3V3 ALERT
         SW2 button one Button: BTN1 GND
         SW3 button two Button: BTN2 GND
         R17 resistor 10k 0402: 3V3 BTN1
         R18 resistor 10k 0402: 3V3 BTN2
         R19 resistor 1k 0402: LED1 LA
         D3 led red 0603: GND LA
         R20 resistor 1k 0402: LED2 LB
         D4 led red 0603: GND LB
         R21 resistor 1k 0402: LED3 LC
         D5 led blue 0603: GND LC
         J3 connector SWD Header_1x05: 3V3 SWDIO SWCLK RST GND
         J4 connector IO Header_1x08: IO1 IO2 IO3 IO4 IO5 IO6 IO7 IO8
         J5 connector UART Header_1x04: 3V3 TX1 RX1 GND
         J6 connector I2C Header_1x04: 3V3 SCL2 SDA2 GND
         R22 resistor 10k 0402: SENSEA AN1
         C15 capacitor 10n 0402: AN1 GND
         R23 resistor 10k 0402: SENSEB AN2
         C16 capacitor 10n 0402: AN2 GND
         J7 connector analog Header_1x04: SENSEA SENSEB 3V3 GND",
    );
    classed(d, "power", 0.3, &["VIN", "VBUS"])
}

/// A copper area over the whole back, or the layer asked for.
pub fn poured(mut d: Design, net: &str, layer: u8) -> Design {
    d.board.zones.push(Zone {
        net: net.into(),
        layer,
        outline: d.board.outline[0].clone(),
    });
    d
}

/// A plain rectangle to place on, instead of a suggested one.
pub fn edged(mut d: Design, name: &str, w: f64, h: f64, layers: u8) -> Design {
    d.name = name.into();
    d.board.layers = layers;
    d.board.outline = vec![vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]];
    d
}
