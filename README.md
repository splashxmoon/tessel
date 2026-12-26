<p align="center">
  <img src="app/icons/128x128@2x.png" width="96" alt="Tessel icon">
</p>

<h1 align="center">Tessel</h1>

<p align="center"><b>Open source CAD where AI agents help you design and test.</b></p>

<p align="center">
  <a href="#what-it-does">What it does</a> ·
  <a href="#how-far-to-trust-it">How far to trust it</a> ·
  <a href="#build-it">Build it</a> ·
  <a href="#where-things-are">Where things are</a> ·
  <a href="#licence">Licence</a>
</p>

![A motor bracket in Tessel, coloured by stress, with a safety factor of 4.5](docs/stress.png)

A 3D model that looks right can still snap, overheat or shake itself apart. Tessel puts the drawing and the testing in one light desktop app. You describe a part or draw it yourself, an agent helps, and you see where it fails before you make it.

> [!NOTE]
> This is an early version. There is no download yet, so you build it from source. It is developed on a Mac with Apple silicon. Windows and Linux have not been tried.

## What it does

**Design**
- Draw and edit parts by hand, or ask an agent. The agent suggests a change, and you keep all of it, part of it or none. Every model is a short script you can read and change.
- Sketches held by rules, press and pull, fillets, holes, shells, assemblies with mates, sizes as sliders, and a history you can roll back.
- A catalogue of screws, nuts, bearings and other bought parts, with a bill of materials.
- Sheet metal with a flat pattern, and frames with a cut list.
- A whole workshop drawing from a model in one step, with sections, tolerances, GD&T frames and tolerance stack-ups, out to DXF and PDF.
- Opens STEP, STL, 3MF, OBJ, DXF, SVG and glTF. Saves STEP, STL and 3MF. A project is one file that keeps every version.

**Test**

| Test | What you learn |
| --- | --- |
| Stress | Whether it holds, how far it bends, and the weakest spot |
| Heat | How warm it gets, and what that does to its strength |
| Vibration and folding | Which speeds make it ring, and when a thin part folds |
| Motion | Whether joints and motors move it without a collision |
| Airflow | How air pushes on it, with propellers and wheels turning |
| Fast air | Nozzles, ducts and shock waves |
| Engine | Thrust and fuel estimates for jet engines and ducted fans |
| Goals | Whether it meets limits you set, such as "holds 50 kg and weighs under 200 g" |
| Explore | The best of many versions, by weight, strength, cost and more |
| Shop check | Whether it can be milled, turned, bent or cut, with a rough cost range |

One button puts the results in a report, as a PDF or a web page.

**Electronics**
- Draw a circuit, or have an agent design it. The parts library has symbols, footprints and real part numbers, and opens KiCad symbols, footprints and boards.
- Lay out the board by hand, or let Tessel place the parts and draw the tracks. Checks run on both the circuit and the copper.
- Simulate it: steady voltages, over time, over frequency, sweeps and noise.
- See the board in 3D and start a case around it. The case follows the board when it changes.
- Save Gerber, drill, parts and placement files for a board maker, checked against that shop's limits.

**Print**
- Built-in slicer with tree supports, painted supports and test prints, and a direct link to Bambu Lab printers.

**Agents**
- Uses the [Claude Code](https://claude.com/claude-code) or Codex you already have installed and signed in to. The agent models the part, runs the tests above and reads the results. Everything else works without one.

<table>
  <tr>
    <td width="50%"><img src="docs/design.png" alt="A bracket in the Design workspace with sliders for its sizes"></td>
    <td width="50%"><img src="docs/heat.png" alt="A phone stand coloured by temperature"></td>
  </tr>
  <tr>
    <td>Every size is a slider, and every step is in the history.</td>
    <td>Five watts in a plastic stand, and where the heat collects.</td>
  </tr>
</table>

## How far to trust it

Tessel's answers are calculations, not proof. When a result isn't good enough to rely on, Tessel holds the number back and says why:

![A thin wing in the wind tunnel, with its drag withheld because the grid is too coarse](docs/airflow.png)

Here is how the wind tunnel compares with published results today, including where it is wrong:

| Case | Tessel | Published |
| --- | --- | --- |
| Cube, face on, drag | 1.00 | 1.05 |
| Sphere at Reynolds 100,000, drag | 0.45 | 0.47 |
| Sphere at Reynolds 1,000,000, drag | 0.10 | 0.13 |
| Wing 22% thick at 8°, lift | 0.91 | 0.95 |
| Body with a diffuser, 50 mm off the road, downforce | 0.64 | 0.73 |
| Car shape (Ahmed body, 25° slant), drag | 0.32 | 0.285 |
| **Car shape (Ahmed body, 35° slant), drag** | **0.35** | **0.26** |
| **Thin wing (NACA 0012) at 8°, lift** | **0.34** | **0.29** |
| **Thin wing (NACA 0012) at 0°, drag** | **0.003** | **0.015** |

Thin wings and the air behind car shapes are the weak spots. Lift on a thin wing at an angle mostly reads 15 to 20% high. The full table is at the top of [`src/cfd/mod.rs`](src/cfd/mod.rs).

Other limits worth knowing:
- The stress check treats a part as solid unless you say how it is printed. Then it gives a range, because how well layers stick differs from print to print.
- No board designed in Tessel has been made and tested yet. Have someone qualified check anything that runs from the mains or charges batteries.
- Engine estimates have only been compared with a few real engines, and only at full power.
- What you see, print and simulate is made of small flat faces. STEP files and measurements use true curves beside them, in a build with OpenCASCADE (see below). A part with a step that can't be followed, such as a hull, a twist or a thread, comes out in facets, and Tessel says which part and why.

Don't use Tessel as the only check on anything that could hurt someone.

## Build it

You need a recent stable [Rust](https://rustup.rs) and [Node.js](https://nodejs.org), and on a Mac the Xcode command line tools.

```sh
git clone https://github.com/splashxmoon/tessel.git
cd tessel
(cd ui && npm ci && npm run build)
cargo run --release -p tessel-app
```

That version can't open STEP files, and saves its own with flat facets. For true curves it needs OpenCASCADE, which this script fetches and builds. The first time takes about ten minutes and needs `cmake`:

```sh
dev/bundle.sh
```

The app lands in `target/release/bundle/macos/Tessel.app`.

There is a command line version too:

```sh
cargo run --release -p tessel -- check examples/motor_bracket.rhai --material PETG
cargo run --release -p tessel -- build examples/gears.rhai gears.step
```

### Run the checks

```sh
cargo fmt --check
cargo clippy --locked --workspace --all-targets
cargo test --locked --workspace
cd ui && npx tsc --noEmit
```

## A model is a script

```rust
let wide = param("width", 40.0, 20.0, 80.0);
let plate = box(wide, 30, 6) - cylinder(5, 20);
part("plate", plate, "#7aa2d6");
made_of("plate", "6061-T6 aluminium");
```

Each `param` becomes a slider. The whole language is in [`src/language.md`](src/language.md), and there are models to start from in [`examples/`](examples).

## Where things are

| Folder | What is in it |
| --- | --- |
| `src/` | The core in Rust: modelling, solvers, slicer, printer link and agents |
| `src/cfd/`, `src/gas/` | The wind tunnel, and fast air |
| `src/stress/`, `src/heat/`, `src/motion/`, `src/engine/` | The other solvers |
| `src/board/` | Circuits, boards, circuit simulation and board shop files |
| `app/` | The desktop app, made with Tauri |
| `ui/` | The interface, in React and three.js |
| `examples/` | Models to open |
| `tests/` | Tests, many against textbook or published figures |

## What comes next

- Signed downloads for Mac and Windows
- Better lift on thin wings, and better drag on car shapes
- Checking the strength figures against real printed parts
- More than one model open at a time

## Licence

Tessel is under the [MIT licence](LICENSE): use it, change it and share it, as long as you keep the copyright notice.

Some parts have their own licences: OpenCASCADE and cadrum ([`licenses/`](licenses)), the interface components ([`ui/src/components/ui/LICENSE`](ui/src/components/ui/LICENSE)) and the font ([`assets/font/OFL.txt`](assets/font/OFL.txt)).
