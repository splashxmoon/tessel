//! The wind tunnel on the graphics chip: the CPU solver's steps as compute
//! shaders, for grids the CPU could not get through.
//!
//! - The CPU path in `cfd` is the reference. It also prepares the grids and
//!   the links and reads the results; only the steps in between run here.
//!   `gpu/tests.rs` holds the two to each other cell by cell.
//! - A step reads each population once and writes it once, and is as fast as
//!   memory is: on an M5 Max copying the numbers takes as long as working
//!   them out. So the memory a cell needs is what counts. The velocities the
//!   CPU keeps beside the populations are worked out again where the eddy
//!   model wants them, and instead of a second copy of the grid there are a
//!   few spare slabs (`Grid::spare`): a step goes through the grid a few
//!   slabs at a time and writes them just behind where it reads, and the
//!   next step comes back the other way.
//! - Work goes out in pieces of a few milliseconds, so that the screen is
//!   drawn in between and a run can be stopped at once.
//! - What this machine's chip cannot do, or a run that fails here, goes to
//!   the CPU, and the notes say so.
//! - Numbers are 32-bit. 16-bit ones run 1.6 to 1.8 times as fast, but the
//!   error they bring grows with the grid: 0.14 % of a sphere's drag at a
//!   Reynolds number of 100 with 24 cells across it, 0.7 % with 48.
//!
//! What finer grids do to the drag of known shapes, by cells across the body
//! (`finer` in `tests/cfd_gpu.rs`, three passes, most not yet settled):
//!
//! | shape                 | drag at so many cells                          | known |
//! |-----------------------|------------------------------------------------|-------|
//! | plate across the flow | 30: 1.04, 60: 1.12, 100: 1.10                  | 1.17  |
//! | cube                  | 40: 0.94, 110: 1.09                            | 1.05  |
//! | sphere, Re 10 000     | 32: 0.450, 64: 0.442, 100: 0.443               | 0.41  |
//! | Ahmed body, 25 deg    | 96: 0.440, 180: 0.379, 300: 0.370              | 0.285 |
//! | Ahmed body, 35 deg    | 96: 0.443, 180: 0.375, 300: 0.369              | 0.26  |
//! | spheroid              | 96: 0.110, 192: 0.131, 300: 0.158              | 0.1   |
//! | NACA 0012, 4 deg      | 120: 0.031, 180: 0.029, 240: 0.030, 320: 0.026 | 0.020 |
//! | NACA 2412, 8 deg      | 120: 0.073, 180: 0.054, 240: 0.060, 320: 0.062 | 0.047 |
//!
//! So cells alone help a blunt car at first and then stop helping, and they
//! do not mend slender bodies: the spheroid moves away from what is known.
//! The lift of the wings does not settle either: 0.33, 0.38, 0.44 and 0.43
//! for the NACA 2412, where 0.37 is known. The layer at the wall, still too
//! thin for these grids, is the likely reason.
//!
//! Shapes with sharp edges also have a ceiling: a cube runs with 200 cells
//! across it, but with 220 the sudden start makes the flow unstable, on the
//! CPU at the same moment as here. A sphere runs with 360, 129 million cells.

mod memory;
mod shader;
#[cfg(test)]
mod tests;

use super::{Field, Frame, Level, Nest, Options};
use shader::Job;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use wgpu::{BufferUsages as Use, PollType};

/// How long one piece of work should keep the chip, in seconds. A screen
/// draws a frame every 8 to 16 ms.
const PIECE: f64 = 0.006;
/// Pieces handed over ahead of time, so that the chip never waits.
const AHEAD: usize = 3;
/// A chip that says nothing for this long has hung.
const PATIENCE: Duration = Duration::from_secs(30);
/// Cells gone through at a time on a large grid.
const CHUNK: usize = 4_000_000;
/// Memory a cell needs in all: 19 numbers, the running sum of the flow, the
/// spare slabs, and the links and lists around the body.
const CELL_BYTES: u64 = 112;
/// The part of a machine's memory a run may take at most, and what is left
/// free for everything else.
const MOST_MEMORY: f64 = 0.6;
const LEFT_FREE: u64 = 3 << 30;
/// No single buffer may be larger, on any chip.
const LARGEST_BUFFER: u64 = u32::MAX as u64;

/// For the tests: 1 pretends there is no graphics chip, 2 lets a run fail
/// after a few rounds, 3 keeps the populations as 16-bit numbers, 4 allows no
/// more cells than the CPU gets.
#[doc(hidden)]
pub static REHEARSE: AtomicU32 = AtomicU32::new(0);

/// How the numbers are kept. The tests compare the ways.
#[derive(Clone, Copy, PartialEq)]
struct Storage {
    /// 16-bit numbers instead of 32.
    half: bool,
    /// Slabs gone through at a time, if not what suits the grid. As many as
    /// the grid has makes the spare slabs a whole second copy.
    chunk: Option<usize>,
}

/// How numbers are kept unless a test asks otherwise.
const PLAIN: Storage = Storage {
    half: false,
    chunk: None,
};

/// A graphics chip that has been found fit for this.
pub(super) struct Chip {
    device: wgpu::Device,
    queue: wgpu::Queue,
    half: bool,
    /// What went wrong, once something has.
    failed: Arc<Mutex<Option<String>>>,
}

static CHIP: Mutex<Option<Arc<Chip>>> = Mutex::new(None);

/// The machine's graphics chip, or why it cannot be used.
pub(super) fn open() -> Result<Arc<Chip>, String> {
    if REHEARSE.load(Ordering::Relaxed) == 1 {
        return Err("no graphics chip was found".into());
    }
    let mut kept = CHIP.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(chip) = kept.as_ref().filter(|c| c.trouble().is_none()) {
        return Ok(chip.clone());
    }
    let chip = Arc::new(Chip::find()?);
    *kept = Some(chip.clone());
    Ok(chip)
}

/// How trying the graphics chip came out.
pub(super) enum Attempt<T> {
    /// It ran there, or was stopped, or went wrong in a way the CPU would
    /// not put right.
    Done(Result<T, String>),
    /// It is for the CPU: why, unless that was asked for.
    Left(Option<String>),
}

/// The chip, for one run.
pub(super) struct Lease {
    chip: Arc<Chip>,
    /// The most cells the run may have.
    pub most_cells: usize,
    /// Why the run is for the CPU after all.
    declined: Mutex<Option<String>>,
}

impl Lease {
    /// Leave the run to the CPU because it needs what the chip cannot do.
    /// Nothing is wrong with the chip, which stays in use for the next run.
    pub fn decline(&self, why: &str) -> String {
        *self.declined.lock().unwrap_or_else(|e| e.into_inner()) = Some(why.into());
        why.into()
    }

    /// Hand the grids to the chip.
    pub fn start(&self, levels: &[Level]) -> Result<Runner, String> {
        let half = REHEARSE.load(Ordering::Relaxed) == 3;
        Runner::with(&self.chip, levels, Storage { half, ..PLAIN })
    }
}

/// Do `run` on the graphics chip if it is wanted and can be done there. When
/// its memory runs out, smaller grids are tried, down to what the CPU does.
pub(super) fn attempt<T>(
    o: &Options,
    run: impl Fn(&Lease) -> Result<T, String>,
) -> Result<Attempt<T>, String> {
    match o.device.as_str() {
        "" | "auto" | "gpu" => {}
        "cpu" => return Ok(Attempt::Left(None)),
        d => {
            return Err(format!(
                "Unknown device \"{d}\". Use auto, cpu or gpu, or leave it out."
            ));
        }
    }
    if let Some(name) = unknown(o) {
        let why = format!("it does not know the option \"{name}\" yet");
        return Ok(Attempt::Left(Some(why)));
    }
    let mut most = usize::MAX;
    loop {
        let chip = match open() {
            Ok(chip) => chip,
            Err(why) => return Ok(Attempt::Left(Some(why))),
        };
        most = most.min(chip.most_cells());
        if REHEARSE.load(Ordering::Relaxed) == 4 {
            most = super::MAX_CELLS;
        }
        let lease = Lease {
            chip,
            most_cells: most,
            declined: Mutex::new(None),
        };
        let result = run(&lease);
        let declined = lease.declined.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(why) = declined.clone() {
            return Ok(Attempt::Left(Some(why)));
        }
        drop(declined);
        let Some(why) = lease.chip.trouble() else {
            return Ok(Attempt::Done(result));
        };
        if why != OUT_OF_MEMORY || most <= super::MAX_CELLS {
            return Ok(Attempt::Left(Some(why)));
        }
        most = (most / 2).max(super::MAX_CELLS);
    }
}

/// Options this path does not know yet and leaves to the CPU: the name of
/// the first one found. Add to it what `cfd` learns before the shaders do.
pub(super) fn unknown(o: &Options) -> Option<&'static str> {
    matches!(o.wall.as_str(), "model" | "slip").then_some("wall")
}

impl Chip {
    fn find() -> Result<Chip, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|_| "no graphics chip was found".to_string())?;
        let info = adapter.get_info();
        if info.device_type == wgpu::DeviceType::Cpu {
            return Err("there is only a pretend graphics chip, run by the CPU".into());
        }
        let limits = adapter.limits();
        if limits.max_storage_buffers_per_shader_stage < 8
            || limits.max_storage_buffer_binding_size < 128 << 20
        {
            return Err(format!("the graphics chip ({}) is too small", info.name));
        }
        let half = adapter.features().contains(wgpu::Features::SHADER_F16);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: limits,
            required_features: adapter.features() & wgpu::Features::SHADER_F16,
            ..Default::default()
        }))
        .map_err(|e| format!("the graphics chip ({}) did not open: {e}", info.name))?;
        let failed = Arc::new(Mutex::new(None));
        let note = |failed: &Arc<Mutex<Option<String>>>, why: String| {
            failed
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_or_insert(why);
        };
        let keep = failed.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            note(
                &keep,
                match e {
                    wgpu::Error::OutOfMemory { .. } => OUT_OF_MEMORY.into(),
                    e => e.to_string(),
                },
            )
        }));
        let keep = failed.clone();
        device.set_device_lost_callback(move |_, why| {
            note(&keep, format!("the graphics chip was lost: {why}"))
        });
        Ok(Chip {
            device,
            queue,
            half,
            failed,
        })
    }

    /// Note down what went wrong, which ends the run and the chip's use, and
    /// hand the words on.
    fn fail(&self, why: impl Into<String>) -> String {
        let why = why.into();
        self.failed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert(why)
            .clone()
    }

    /// What went wrong, if anything has.
    pub fn trouble(&self) -> Option<String> {
        self.failed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// The most cells a run may have: what fits in the memory that is free
    /// now, with room left for everything else.
    pub fn most_cells(&self) -> usize {
        let (total, free) = memory::free().unwrap_or((8 << 30, 4 << 30));
        let room = free
            .saturating_sub(LEFT_FREE)
            .min((total as f64 * MOST_MEMORY) as u64);
        ((room / CELL_BYTES) as usize).max(super::MAX_CELLS)
    }

    fn buffer(&self, bytes: u64, usage: Use) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            // Buffers go by whole words, and an empty one cannot be bound.
            size: bytes.max(16).next_multiple_of(4),
            usage: usage | Use::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn filled(&self, words: &[u32]) -> wgpu::Buffer {
        let b = self.buffer(words.len() as u64 * 4, Use::STORAGE);
        for (k, part) in words.chunks(1 << 22).enumerate() {
            self.queue
                .write_buffer(&b, (k as u64) << 24, as_bytes(part));
            // Hand it over now and then, or it all waits in memory twice.
            self.queue.submit([]);
        }
        b
    }

    fn wait(&self, index: Option<wgpu::SubmissionIndex>) -> Result<(), String> {
        let done = self.device.poll(PollType::Wait {
            submission_index: index,
            timeout: Some(PATIENCE),
        });
        if done.is_err() {
            self.fail("the graphics chip stopped answering");
        }
        self.trouble().map_or(Ok(()), Err)
    }

    /// Copy the start of `from` into `into`, by way of `stage`, a buffer
    /// that can be read.
    fn read(
        &self,
        from: &wgpu::Buffer,
        stage: &wgpu::Buffer,
        into: &mut [u8],
    ) -> Result<(), String> {
        let size = stage.size() as usize;
        for (k, part) in into.chunks_mut(size).enumerate() {
            let mut e = self.device.create_command_encoder(&Default::default());
            let bytes = (part.len() as u64).next_multiple_of(4);
            e.copy_buffer_to_buffer(from, (k * size) as u64, stage, 0, bytes);
            let index = self.queue.submit([e.finish()]);
            let (tell, told) = mpsc::channel();
            stage.map_async(wgpu::MapMode::Read, 0..bytes, move |r| {
                let _ = tell.send(r.is_ok());
            });
            self.wait(Some(index))?;
            if told.recv_timeout(PATIENCE) != Ok(true) {
                return Err(self.fail("the graphics chip's memory could not be read"));
            }
            let view = stage
                .get_mapped_range(0..bytes)
                .map_err(|e| self.fail(e.to_string()))?;
            part.copy_from_slice(&view[..part.len()]);
            drop(view);
            stage.unmap();
        }
        Ok(())
    }

    fn stage(&self, bytes: u64) -> wgpu::Buffer {
        self.buffer(bytes, Use::MAP_READ)
    }
}

/// What a failed run says when memory ran out: worth another try smaller.
pub(super) const OUT_OF_MEMORY: &str = "the graphics chip ran out of memory";

/// Plain numbers that may be looked at as bytes.
trait Plain: Copy {}
impl Plain for u32 {}
impl Plain for f32 {}
impl Plain for [f32; 4] {}

fn as_bytes<T: Plain>(v: &[T]) -> &[u8] {
    // SAFETY: `Plain` types have no gaps and any bytes will do.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), size_of_val(v)) }
}

fn as_bytes_mut<T: Plain>(v: &mut [T]) -> &mut [u8] {
    // SAFETY: as above, and every pattern of bits is a number.
    unsafe { std::slice::from_raw_parts_mut(v.as_mut_ptr().cast(), size_of_val(v)) }
}

/// A grid's populations and what is known of its cells.
struct Grid {
    parts: Vec<wgpu::Buffer>,
    taus: wgpu::Buffer,
    /// A bit for each cell that `step` is to leave alone.
    mask: wgpu::Buffer,
    sum: Option<wgpu::Buffer>,
    /// Slabs gone through at a time, and slabs the buffers hold more than
    /// the grid has: one more, so that writing never reaches what is still
    /// to be read.
    chunk: usize,
    spare: usize,
    cells: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Pipe {
    Step,
    Wall,
    Down,
    Up,
    Start,
    Far,
    Average,
    Fastest,
    Gather,
}

/// One dispatch.
#[derive(Clone, Copy)]
struct Order {
    pipe: Pipe,
    /// The bind group and the place of the job among all jobs.
    bind: usize,
    job: u32,
    groups: [u32; 3],
    /// What it costs, in cells stepped.
    cost: u64,
}

/// The cells beside the body, as the shader wants them.
#[derive(Default)]
struct Beside {
    touches: Vec<u32>,
    links: Vec<u32>,
    /// Per slab, how many of those cells come before it.
    before: Vec<usize>,
}

impl Beside {
    fn new(level: &Level) -> Beside {
        let mut b = Beside::default();
        let mut links = 0;
        for (z, slab) in level.links.iter().enumerate() {
            b.before.push(b.touches.len() / 3);
            for y in 0..level.n[1] {
                let row = &slab[level.rows[z][y] as usize..level.rows[z][y + 1] as usize];
                for cell in row.chunk_by(|a, b| a.x == b.x) {
                    b.touches.extend([
                        cell[0].x | (y as u32) << 16,
                        z as u32 | (cell.len() as u32) << 16,
                        links,
                    ]);
                    for l in cell {
                        b.links.push(l.q.to_bits());
                        b.links.extend(l.n.map(f32::to_bits));
                        b.links.push(l.dir as u32 | (l.far as u32) << 5);
                    }
                    links += cell.len() as u32;
                }
            }
        }
        b.before.push(b.touches.len() / 3);
        b
    }
}

/// Cells wanted for the picture shown during a run: which, and where each
/// one's flow is found in the list that comes back.
struct Wanted {
    /// Per grid: a bit for each cell, and how many come before each word.
    bits: Vec<Vec<u64>>,
    before: Vec<Vec<u32>>,
    /// Where each grid's cells start in the list.
    start: Vec<usize>,
    out: Vec<wgpu::Buffer>,
    stage: wgpu::Buffer,
    counts: Vec<usize>,
}

impl Wanted {
    fn place(&self, l: usize, i: usize) -> usize {
        let (word, bit) = (i / 64, i % 64);
        let below = self.bits[l][word] & ((1u64 << bit) - 1);
        self.start[l] + self.before[l][word] as usize + below.count_ones() as usize
    }
}

/// A run in progress on the chip.
pub(super) struct Runner {
    chip: Arc<Chip>,
    grids: Vec<Grid>,
    pipes: Vec<Option<wgpu::ComputePipeline>>,
    /// Bind groups by what they are for: see `binding`.
    binds: Vec<wgpu::BindGroup>,
    jobs: wgpu::Buffer,
    job_size: u64,
    /// The orders of one round, by the side the outermost grid starts on.
    /// Every finer grid takes an even number of steps in a round and ends
    /// where it began.
    rounds: [Vec<Order>; 2],
    average: [Vec<Order>; 2],
    fastest: [Vec<Order>; 2],
    far: [Vec<(Order, Job)>; 2],
    /// The side the outermost grid's populations are on.
    side: usize,
    sums: wgpu::Buffer,
    sums_stage: wgpu::Buffer,
    sum_count: usize,
    top: wgpu::Buffer,
    wanted: Option<Wanted>,
    pace: Pace,
    done: u32,
}

/// Work handed over and not yet done, and how fast the chip gets through it.
struct Pace {
    /// Cells a second.
    rate: f64,
    out: VecDeque<(wgpu::SubmissionIndex, u64, Instant)>,
    last_done: Instant,
}

/// Binding places in `Runner::binds`, per grid.
const STEP: usize = 0;
const WITH_SUM: usize = 1;
const WITH_TOP: usize = 2;
const TO_FINER: usize = 3;
const KINDS: usize = 4;

/// The outside of a box, one cell thick from `inner` to `outer`, as boxes
/// that do not overlap. Each is its first cell and its size.
fn shell(outer: [[usize; 3]; 2], inner: [[usize; 3]; 2]) -> Vec<[[u32; 3]; 2]> {
    let mut boxes = Vec::new();
    let [mut a, mut b] = outer;
    for k in [2, 1, 0] {
        for (from, to) in [(a[k], inner[0][k]), (inner[1][k], b[k])] {
            if to > from {
                let (mut lo, mut hi) = (a, b);
                (lo[k], hi[k]) = (from, to);
                if (0..3).all(|k| hi[k] > lo[k]) {
                    boxes.push([
                        lo.map(|v| v as u32),
                        std::array::from_fn(|k| (hi[k] - lo[k]) as u32),
                    ]);
                }
            }
        }
        (a[k], b[k]) = (a[k].max(inner[0][k]), b[k].min(inner[1][k]));
    }
    boxes
}

impl Runner {
    /// Hand the grids to the chip and start them as `Level::start` does.
    fn with(chip: &Arc<Chip>, levels: &[Level], storage: Storage) -> Result<Runner, String> {
        if storage.half && !chip.half {
            return Err(chip.fail("this chip has no 16-bit numbers"));
        }
        let chain = levels.iter().enumerate().all(|(l, v)| {
            v.kids.iter().eq((l + 1 < levels.len()).then_some(&(l + 1)))
                && v.cut.is_none()
                && v.wall.is_none()
        });
        if !chain {
            return Err(chip.fail("it was given grids it cannot do"));
        }
        if levels.iter().any(|l| l.n.iter().any(|n| *n >= 1 << 16)) {
            return Err(chip.fail("the grid is too long for the graphics chip"));
        }
        let number = if storage.half { 2 } else { 4 };
        let mut grids = Vec::new();
        let mut jobs: Vec<Job> = Vec::new();
        let beside = Beside::new(levels.last().unwrap());
        for level in levels {
            let [nx, ny, nz] = level.n;
            let cells = level.cells();
            // Small grids are not worth cutting up.
            let chunk = if let Some(chunk) = storage.chunk {
                chunk.min(nz)
            } else if cells <= CHUNK / 4 {
                nz
            } else if cells <= CHUNK {
                nz.div_ceil(4)
            } else {
                (CHUNK / (nx * ny)).clamp(4, nz)
            };
            let spare = chunk + 1;
            let total = (nx * ny * (nz + spare)) as u64;
            if total * shader::SHARE as u64 * number > LARGEST_BUFFER
                || cells as u64 * 16 > LARGEST_BUFFER
                || total * shader::SHARE as u64 * number
                    > chip.device.limits().max_storage_buffer_binding_size
            {
                return Err(chip.fail("the grid is too large for the graphics chip's buffers"));
            }
            let parts = (0..shader::PARTS)
                .map(|g| {
                    let held = shader::SHARE.min(super::Q - g * shader::SHARE) as u64;
                    chip.buffer(total * held * number, Use::STORAGE | Use::COPY_SRC)
                })
                .collect();
            let tau: Vec<u32> = level.tau.iter().map(|t| t.to_bits()).collect();
            let mut solid = vec![0u32; level.solid.len().div_ceil(32)];
            for (i, s) in level.solid.iter().enumerate() {
                solid[i / 32] |= (*s as u32) << (i % 32);
            }
            grids.push(Grid {
                parts,
                taus: chip.filled(&tau),
                mask: chip.filled(&solid),
                sum: None,
                chunk,
                spare,
                cells,
            });
        }
        chip.trouble().map_or(Ok(()), Err)?;

        // The cells beside the body, 64 to a group.
        let touches = chip.filled(&beside.touches);
        let links = chip.filled(&beside.links);
        let finest = levels.len() - 1;
        let chunks = |l: usize| {
            let nz = levels[l].n[2];
            (0..nz).step_by(grids[l].chunk)
        };
        let mut group = 0;
        let mut group_of = Vec::new();
        for z in chunks(finest) {
            let end = (z + grids[finest].chunk).min(levels[finest].n[2]);
            group_of.push(group);
            group += (beside.before[end] - beside.before[z]).div_ceil(64);
        }
        let sum_count = 12 * group;
        let sums = chip.buffer(sum_count as u64 * 4, Use::STORAGE | Use::COPY_SRC);
        let sums_stage = chip.stage(sum_count as u64 * 4);
        let top = chip.buffer(16, Use::STORAGE | Use::COPY_SRC);

        // Pipelines, of the kinds in `Pipe`.
        let layouts: Vec<Option<wgpu::BindGroupLayout>> = (0..=8)
            .map(|n| (n >= 5).then(|| layout(&chip.device, n)))
            .collect();
        let half = storage.half;
        let sources = [
            (shader::step(half), 6),
            (shader::wall(half), 8),
            (shader::down(half), 8),
            (shader::up(half), 8),
            (shader::start(half), 6),
            (shader::far(half), 6),
            (shader::average(half), 5),
            (shader::fastest(half), 5),
            (shader::gather(half), 6),
        ];
        let pipes = sources
            .into_iter()
            .map(|(text, n)| Some(pipeline(&chip.device, text, layouts[n].as_ref().unwrap())))
            .collect();
        chip.trouble().map_or(Ok(()), Err)?;

        // Every dispatch of a round, for both sides the outermost grid can
        // be on. `at` tells where each grid's populations lie.
        let base = |l: usize| -> Job {
            let lv = &levels[l];
            let small = |v: [usize; 3]| v.map(|v| v as u32);
            let mut flags = 0;
            for (on, flag) in [
                (l == finest && !lv.solid.is_empty(), shader::BODY),
                (lv.ground, shader::GROUND),
                (lv.slippery, shader::SLIPPERY),
                (lv.outer, shader::OUTER),
            ] {
                flags |= on as u32 * flag;
            }
            let [hole_lo, hole_hi] = lv.holes.first().copied().unwrap_or_default().map(small);
            Job {
                n: small(lv.n),
                lo: small(lv.lo),
                hi: small(lv.hi),
                hole_lo,
                hole_hi,
                flags,
                total: (lv.n[0] * lv.n[1] * (lv.n[2] + grids[l].spare)) as u32,
                speed: lv.speed,
                les: lv.les,
                uneven: if lv.les > 0.0 { 0.05 * lv.speed } else { 0.0 },
                pivot: lv.pivot.map(|v| v as f32),
                ..Job::default()
            }
        };
        // Where a grid's cell 0 lies in its buffers, in slabs, by side.
        let up = |l: usize, side: usize| (if side == 0 { grids[l].spare } else { 0 }) as u32;
        let over_all = |l: usize, side: usize, pipe: Pipe, bind: usize, jobs: &mut Vec<Job>| {
            let mut orders = Vec::new();
            let lv = &levels[l];
            for z in chunks(l) {
                let deep = grids[l].chunk.min(lv.n[2] - z);
                jobs.push(Job {
                    z0: z as u32,
                    from: up(l, side),
                    ..base(l)
                });
                orders.push(Order {
                    pipe,
                    bind,
                    job: jobs.len() as u32 - 1,
                    groups: [lv.n[0].div_ceil(64) as u32, lv.n[1] as u32, deep as u32],
                    cost: (lv.n[0] * lv.n[1] * deep) as u64,
                });
            }
            orders
        };
        let mut rounds = [Vec::new(), Vec::new()];
        let mut average = [Vec::new(), Vec::new()];
        let mut fastest = [Vec::new(), Vec::new()];
        let mut far = [Vec::new(), Vec::new()];
        for start in 0..2 {
            let mut side = vec![0; levels.len()];
            side[0] = start;
            // The order grids move in, as `Nest::advance` has it.
            let mut plan = Vec::new();
            fn visit(l: usize, last: usize, plan: &mut Vec<(char, usize)>) {
                if l < last {
                    plan.push(('d', l));
                    visit(l + 1, last, plan);
                    visit(l + 1, last, plan);
                    plan.push(('u', l));
                }
                plan.push(('s', l));
            }
            visit(0, finest, &mut plan);
            // Jobs that come back within a round are kept once.
            type Key = (char, usize, usize, usize);
            let mut known: Vec<(Key, Vec<Order>)> = Vec::new();
            for (what, l) in plan {
                let finer = if what == 's' { 0 } else { side[l + 1] };
                let key = (what, l, side[l], finer);
                if let Some((_, orders)) = known.iter().find(|(k, _)| *k == key) {
                    rounds[start].extend_from_slice(orders);
                } else {
                    let mut orders = Vec::new();
                    if what == 's' {
                        let mut slabs: Vec<usize> = chunks(l).collect();
                        // Towards the side the spare slabs are on.
                        if side[l] == 1 {
                            slabs.reverse();
                        }
                        for z in slabs {
                            let lv = &levels[l];
                            let deep = grids[l].chunk.min(lv.n[2] - z);
                            let job = Job {
                                z0: z as u32,
                                from: up(l, side[l]),
                                to: up(l, 1 - side[l]),
                                ..base(l)
                            };
                            jobs.push(job);
                            orders.push(Order {
                                pipe: Pipe::Step,
                                bind: l * KINDS + STEP,
                                job: jobs.len() as u32 - 1,
                                groups: [lv.n[0].div_ceil(64) as u32, lv.n[1] as u32, deep as u32],
                                cost: (lv.n[0] * lv.n[1] * deep) as u64,
                            });
                            if l < finest {
                                continue;
                            }
                            let (a, b) = (beside.before[z], beside.before[z + deep]);
                            if b > a {
                                jobs.push(Job {
                                    first: a as u32,
                                    count: (b - a) as u32,
                                    group: group_of[z / grids[l].chunk] as u32,
                                    ..job
                                });
                                orders.push(Order {
                                    pipe: Pipe::Wall,
                                    bind: levels.len() * KINDS,
                                    job: jobs.len() as u32 - 1,
                                    groups: [(b - a).div_ceil(64) as u32, 1, 1],
                                    cost: 8 * (b - a) as u64,
                                });
                            }
                        }
                    } else {
                        let (lv, child) = (&levels[l], &levels[l + 1]);
                        let small = |v: [usize; 3]| v.map(|v| v as u32);
                        let job = Job {
                            from: up(l, side[l]),
                            child_n: small(child.n),
                            child_from: up(l + 1, finer),
                            child_lo: small(child.lo),
                            child_total: base(l + 1).total,
                            child_at: small(child.at),
                            ..base(l)
                        };
                        let (pipe, boxes) = if what == 'd' {
                            let under = [0, 0, child.ground as usize];
                            (Pipe::Down, shell([under, child.n], [child.lo, child.hi]))
                        } else {
                            let [a, b] = lv.holes[0];
                            let mut inner = [a.map(|v| v + 1), b.map(|v| v - 1)];
                            if lv.ground {
                                inner[0][2] = a[2];
                            }
                            (Pipe::Up, shell([a, b], inner))
                        };
                        for [box_lo, box_n] in boxes {
                            jobs.push(Job {
                                box_lo,
                                box_n,
                                ..job
                            });
                            orders.push(Order {
                                pipe,
                                bind: l * KINDS + TO_FINER,
                                job: jobs.len() as u32 - 1,
                                groups: box_n.map(|n| n.div_ceil(4)),
                                cost: box_n.iter().map(|n| *n as u64).product(),
                            });
                        }
                    }
                    rounds[start].extend_from_slice(&orders);
                    known.push((key, orders));
                }
                if what == 's' {
                    side[l] = 1 - side[l];
                }
            }
            // Between rounds every finer grid is on side 0.
            for l in 0..levels.len() {
                let side = if l == 0 { start } else { 0 };
                let bind = l * KINDS;
                average[start].extend(over_all(l, side, Pipe::Average, bind + WITH_SUM, &mut jobs));
                fastest[start].extend(over_all(l, side, Pipe::Fastest, bind + WITH_TOP, &mut jobs));
            }
            // The inlet and the sides; the outlet looks after itself.
            let lv = &levels[0];
            let [nx, ny, nz] = lv.n;
            let ground = lv.ground as usize;
            for [box_lo, box_n] in shell(
                [[0, 0, ground], [nx, ny, nz]],
                [[1, 1, 1], [nx, ny - 1, nz - 1]],
            ) {
                let job = Job {
                    from: up(0, start),
                    box_lo,
                    box_n,
                    ..base(0)
                };
                jobs.push(job);
                let order = Order {
                    pipe: Pipe::Far,
                    bind: STEP,
                    job: jobs.len() as u32 - 1,
                    groups: box_n.map(|n| n.div_ceil(4)),
                    cost: box_n.iter().map(|n| *n as u64).product(),
                };
                far[start].push((order, job));
            }
        }
        let mut begin = Vec::new();
        for l in 0..levels.len() {
            begin.extend(over_all(l, 0, Pipe::Start, l * KINDS + STEP, &mut jobs));
        }
        // One place each for the pictures' jobs, written when wanted.
        let gather_jobs = jobs.len();
        jobs.extend((0..2 * levels.len()).map(|k| {
            let (l, start) = (k / 2, k % 2);
            Job {
                from: up(l, if l == 0 { start } else { 0 }),
                ..base(l)
            }
        }));
        debug_assert_eq!(gather_jobs + 2 * levels.len(), jobs.len());

        let align = chip.device.limits().min_uniform_buffer_offset_alignment as u64;
        let job_size = (size_of::<Job>() as u64).next_multiple_of(align.max(16));
        let job_buffer = chip.buffer(job_size * jobs.len() as u64, Use::UNIFORM);
        for (k, job) in jobs.iter().enumerate() {
            chip.queue
                .write_buffer(&job_buffer, k as u64 * job_size, job.bytes());
        }

        // The sums of the flow, and everything bound to its place.
        for g in &mut grids {
            g.sum = Some(chip.buffer(g.cells as u64 * 16, Use::STORAGE | Use::COPY_SRC));
        }
        let mut binds = Vec::new();
        for (l, g) in grids.iter().enumerate() {
            let sets = [
                vec![&g.taus, &g.mask],
                vec![g.sum.as_ref().unwrap()],
                vec![&top],
                grids
                    .get(l + 1)
                    .map_or(Vec::new(), |f| f.parts.iter().collect()),
            ];
            debug_assert_eq!(sets.len(), KINDS);
            for extra in sets {
                // The finest grid hands nothing down: fill its place.
                let extra = if extra.is_empty() { vec![&top] } else { extra };
                let all: Vec<&wgpu::Buffer> = g.parts.iter().chain(extra).collect();
                let layout = layouts[all.len()].as_ref().unwrap();
                binds.push(bind(&chip.device, layout, &job_buffer, &all));
            }
        }
        let g = &grids[finest];
        let all: Vec<&wgpu::Buffer> = g
            .parts
            .iter()
            .chain([&g.taus, &touches, &links, &sums])
            .collect();
        binds.push(bind(
            &chip.device,
            layouts[8].as_ref().unwrap(),
            &job_buffer,
            &all,
        ));
        chip.trouble().map_or(Ok(()), Err)?;

        let mut runner = Runner {
            chip: chip.clone(),
            grids,
            pipes,
            binds,
            jobs: job_buffer,
            job_size,
            rounds,
            average,
            fastest,
            far,
            side: 0,
            sums,
            sums_stage,
            sum_count,
            top,
            wanted: None,
            pace: Pace {
                rate: 5e8,
                out: VecDeque::new(),
                last_done: Instant::now(),
            },
            done: 0,
        };
        runner.issue(&begin, None)?;
        runner.settle()?;
        // From here on the step leaves the cells beside the body alone too.
        let level = &levels[finest];
        let mut mask = vec![0u32; level.solid.len().div_ceil(32)];
        for (i, s) in level.solid.iter().enumerate() {
            mask[i / 32] |= (*s as u32) << (i % 32);
        }
        for t in beside.touches.chunks_exact(3) {
            let (x, y, z) = (t[0] & 0xffff, t[0] >> 16, t[1] & 0xffff);
            let i = (z as usize * level.n[1] + y as usize) * level.n[0] + x as usize;
            mask[i / 32] |= 1 << (i % 32);
        }
        for (k, part) in mask.chunks(1 << 22).enumerate() {
            chip.queue
                .write_buffer(&runner.grids[finest].mask, (k as u64) << 24, as_bytes(part));
        }
        chip.queue.submit([]);
        chip.trouble().map_or(Ok(()), Err)?;
        Ok(runner)
    }

    /// Hand orders over in pieces of a few milliseconds. Says false when
    /// `cancel` was set before all had gone out.
    fn issue(&mut self, orders: &[Order], cancel: Option<&AtomicBool>) -> Result<bool, String> {
        let mut k = 0;
        while k < orders.len() {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Ok(false);
            }
            let most = (self.pace.rate * PIECE) as u64;
            let mut cost = 0;
            let mut e = self.chip.device.create_command_encoder(&Default::default());
            {
                let mut pass = e.begin_compute_pass(&Default::default());
                let mut pipe = None;
                while k < orders.len() && (cost == 0 || cost + orders[k].cost <= most) {
                    let o = &orders[k];
                    if pipe != Some(o.pipe) {
                        pass.set_pipeline(self.pipes[o.pipe as usize].as_ref().unwrap());
                        pipe = Some(o.pipe);
                    }
                    let at = (o.job as u64 * self.job_size) as u32;
                    pass.set_bind_group(0, &self.binds[o.bind], &[at]);
                    pass.dispatch_workgroups(o.groups[0], o.groups[1], o.groups[2]);
                    // Each dispatch costs something however small it is.
                    cost += o.cost + 10_000;
                    k += 1;
                }
            }
            let index = self.chip.queue.submit([e.finish()]);
            self.pace.out.push_back((index, cost, Instant::now()));
            while self.pace.out.len() >= AHEAD {
                self.finish_one()?;
            }
        }
        Ok(true)
    }

    /// Wait for the oldest piece, and learn from it how fast the chip is.
    fn finish_one(&mut self) -> Result<(), String> {
        let Some((index, cost, sent)) = self.pace.out.pop_front() else {
            return Ok(());
        };
        self.chip.wait(Some(index))?;
        let now = Instant::now();
        let took = (now - sent.max(self.pace.last_done)).as_secs_f64();
        self.pace.last_done = now;
        // A piece that was done before it was asked after says nothing.
        if took > 2e-4 {
            let rate = (cost as f64 / took).clamp(1e7, 2e10);
            self.pace.rate = 0.8 * self.pace.rate + 0.2 * rate;
        }
        Ok(())
    }

    /// Wait until everything handed over is done.
    fn settle(&mut self) -> Result<(), String> {
        while !self.pace.out.is_empty() {
            self.finish_one()?;
        }
        Ok(())
    }

    /// `Nest::advance` for one step of the outermost grid. With `read`, the
    /// force summed since it was last read is added to `force`.
    pub fn round(
        &mut self,
        force: &mut [f64; 9],
        read: bool,
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        if REHEARSE.load(Ordering::Relaxed) == 2 {
            self.done += 1;
            if self.done > 5 {
                return Err(self.chip.fail("a failure was rehearsed"));
            }
        }
        let orders = std::mem::take(&mut self.rounds[self.side]);
        let whole = self.issue(&orders, Some(cancel));
        self.rounds[self.side] = orders;
        if !whole? {
            // Stopped in the middle: nothing after this is of use.
            return self.settle();
        }
        self.side = 1 - self.side;
        if read {
            self.settle()?;
            let mut sums = vec![[0.0f32; 4]; self.sum_count / 4];
            self.chip
                .read(&self.sums, &self.sums_stage, as_bytes_mut(&mut sums))?;
            for (k, part) in sums.iter().enumerate() {
                for a in 0..3 {
                    force[3 * (k % 3) + a] += part[a] as f64;
                }
            }
            let mut e = self.chip.device.create_command_encoder(&Default::default());
            e.clear_buffer(&self.sums, 0, None);
            self.chip.queue.submit([e.finish()]);
        }
        Ok(())
    }

    /// `Level::far_field` on the outermost grid.
    pub fn far_field(
        &mut self,
        ground: bool,
        centre: [f32; 3],
        volume: f32,
        cda: f32,
    ) -> Result<(), String> {
        let pi = std::f32::consts::PI;
        let twin = if ground { 2.0 } else { 1.0 };
        let mut orders = Vec::new();
        for (order, job) in &self.far[self.side] {
            let job = Job {
                centre,
                dipole: twin * 3.0 * volume / (8.0 * pi),
                source: twin * cda / (8.0 * pi),
                ..*job
            };
            self.chip
                .queue
                .write_buffer(&self.jobs, order.job as u64 * self.job_size, job.bytes());
            orders.push(*order);
        }
        self.issue(&orders, None).map(|_| ())
    }

    /// The highest speed on any grid, or infinity if any cell is no longer
    /// a number.
    pub fn fastest(&mut self) -> Result<f32, String> {
        self.chip.queue.write_buffer(&self.top, 0, &[0; 16]);
        let orders = std::mem::take(&mut self.fastest[self.side]);
        let sent = self.issue(&orders, None);
        self.fastest[self.side] = orders;
        sent?;
        self.settle()?;
        let mut bits = [0u32];
        let stage = self.chip.stage(16);
        self.chip.read(&self.top, &stage, as_bytes_mut(&mut bits))?;
        let square = f32::from_bits(bits[0]);
        Ok(if square.is_finite() {
            square.sqrt()
        } else {
            f32::INFINITY
        })
    }

    /// Add the flow as it is now to the running sums.
    pub fn average(&mut self) -> Result<(), String> {
        let orders = std::mem::take(&mut self.average[self.side]);
        let sent = self.issue(&orders, None);
        self.average[self.side] = orders;
        sent.map(|_| ())
    }

    /// The running sums of the flow, per grid. The populations are let go
    /// first: this is the end of the run.
    pub fn sums(mut self) -> Result<Vec<Vec<[f32; 4]>>, String> {
        self.settle()?;
        for g in &self.grids {
            for b in &g.parts {
                b.destroy();
            }
        }
        let stage = self.chip.stage(64 << 20);
        let mut all = Vec::new();
        for g in &mut self.grids {
            let mut v = vec![[0.0f32; 4]; g.cells];
            let sum = g.sum.take().unwrap();
            self.chip.read(&sum, &stage, as_bytes_mut(&mut v))?;
            sum.destroy();
            all.push(v);
        }
        Ok(all)
    }

    /// `Nest::preview`: the flow at this instant.
    pub fn preview(&mut self, nest: &Nest, fr: Frame) -> Result<Field, String> {
        if self.wanted.is_none() {
            self.wanted = Some(self.want(nest, fr)?);
        }
        let w = self.wanted.as_ref().unwrap();
        let mut orders = Vec::new();
        let gather = self.binds.len() - self.grids.len();
        let first_job = self.jobs.size() / self.job_size - 2 * self.grids.len() as u64;
        for (l, count) in w.counts.iter().enumerate() {
            if *count == 0 {
                continue;
            }
            orders.push(Order {
                pipe: Pipe::Gather,
                bind: gather + l,
                job: first_job as u32 + 2 * l as u32 + self.side as u32,
                groups: [
                    count.div_ceil(64).min(1024) as u32,
                    count.div_ceil(65536) as u32,
                    1,
                ],
                cost: *count as u64,
            });
        }
        self.issue(&orders, None)?;
        self.settle()?;
        let w = self.wanted.as_ref().unwrap();
        let mut flow = vec![[0.0f32; 4]; w.counts.iter().sum()];
        let mut rest = &mut flow[..];
        for (l, count) in w.counts.iter().enumerate() {
            let (here, after) = rest.split_at_mut(*count);
            if *count > 0 {
                self.chip.read(&w.out[l], &w.stage, as_bytes_mut(here))?;
            }
            rest = after;
        }
        Ok(nest.picture(fr, super::PREVIEW_CELLS, &|l, i| flow[w.place(l, i)]))
    }

    /// Find which cells a picture is made from, by drawing it once.
    fn want(&mut self, nest: &Nest, fr: Frame) -> Result<Wanted, String> {
        let marks: Vec<Vec<AtomicU64>> = self
            .grids
            .iter()
            .map(|g| {
                (0..g.cells.div_ceil(64))
                    .map(|_| AtomicU64::new(0))
                    .collect()
            })
            .collect();
        nest.picture(fr, super::PREVIEW_CELLS, &|l, i| {
            marks[l][i / 64].fetch_or(1 << (i % 64), Ordering::Relaxed);
            [0.0; 4]
        });
        let bits: Vec<Vec<u64>> = marks
            .into_iter()
            .map(|m| m.into_iter().map(AtomicU64::into_inner).collect())
            .collect();
        let (mut before, mut start, mut counts) = (Vec::new(), Vec::new(), Vec::new());
        let (mut lists, mut out) = (Vec::new(), Vec::new());
        let mut all = 0;
        let first_job = self.jobs.size() / self.job_size - 2 * self.grids.len() as u64;
        for (l, bits) in bits.iter().enumerate() {
            let mut list = Vec::new();
            let mut sums = Vec::with_capacity(bits.len());
            for (k, word) in bits.iter().enumerate() {
                sums.push(list.len() as u32);
                let mut left = *word;
                while left != 0 {
                    list.push((k * 64) as u32 + left.trailing_zeros());
                    left &= left - 1;
                }
            }
            start.push(all);
            all += list.len();
            counts.push(list.len());
            before.push(sums);
            lists.push(self.chip.filled(&list));
            out.push(
                self.chip
                    .buffer(list.len() as u64 * 16, Use::STORAGE | Use::COPY_SRC),
            );
            for side in 0..2 {
                let at = (first_job + 2 * l as u64 + side) * self.job_size;
                self.chip.queue.write_buffer(
                    &self.jobs,
                    at + std::mem::offset_of!(Job, count) as u64,
                    &(list.len() as u32).to_ne_bytes(),
                );
            }
        }
        let layout = layout(&self.chip.device, 6);
        for (l, g) in self.grids.iter().enumerate() {
            let all: Vec<&wgpu::Buffer> = g.parts.iter().chain([&lists[l], &out[l]]).collect();
            self.binds
                .push(bind(&self.chip.device, &layout, &self.jobs, &all));
        }
        Ok(Wanted {
            bits,
            before,
            start,
            out,
            stage: self.chip.stage(16 << 20),
            counts,
        })
    }
}

/// The job, then `n` buffers of numbers.
fn layout(device: &wgpu::Device, n: usize) -> wgpu::BindGroupLayout {
    let entries: Vec<wgpu::BindGroupLayoutEntry> = (0..=n as u32)
        .map(|binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: if binding == 0 {
                    wgpu::BufferBindingType::Uniform
                } else {
                    wgpu::BufferBindingType::Storage { read_only: false }
                },
                has_dynamic_offset: binding == 0,
                min_binding_size: None,
            },
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &entries,
    })
}

fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    jobs: &wgpu::Buffer,
    buffers: &[&wgpu::Buffer],
) -> wgpu::BindGroup {
    let mut entries = vec![wgpu::BindGroupEntry {
        binding: 0,
        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer: jobs,
            offset: 0,
            size: std::num::NonZeroU64::new(size_of::<Job>() as u64),
        }),
    }];
    entries.extend(
        buffers
            .iter()
            .enumerate()
            .map(|(k, b)| wgpu::BindGroupEntry {
                binding: k as u32 + 1,
                resource: b.as_entire_binding(),
            }),
    );
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}

fn pipeline(
    device: &wgpu::Device,
    text: String,
    layout: &wgpu::BindGroupLayout,
) -> wgpu::ComputePipeline {
    let text = wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(text.into()),
    };
    // SAFETY: the shaders are this crate's own. Every loop in them ends, no
    // number is divided by zero as an integer, and every index comes from a
    // cell checked against the grid the buffers were made for.
    let module = unsafe {
        device.create_shader_module_trusted(text, wgpu::ShaderRuntimeChecks::unchecked())
    };
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: Some(&layout),
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions {
            zero_initialize_workgroup_memory: false,
            ..Default::default()
        },
        cache: None,
    })
}
