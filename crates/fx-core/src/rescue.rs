//! Getting as much as can be got off a drive that is failing, into an image, the way GNU ddrescue
//! does it: the easy parts first and fast, the damaged ones later and slowly, with a map of
//! what has been done so that it can be stopped and gone on with.
//!
//! The map is in ddrescue's mapfile format, so its tools can read it and ddrescue itself can
//! go on from it.
//!
//! The phases are these. Copying reads large pieces and gets away from trouble by skipping
//! ahead, in three passes: one forwards, one backwards over what was skipped, and one that
//! skips nothing. Trimming reads each failed piece sector by sector from both ends until a bad
//! sector. Scraping reads the sectors left in the middle. Retrying asks for the bad ones again,
//! turning round each time.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::backup;
use crate::copy::Cancel;
use crate::device::BlockDevice;
use crate::error::{Error, Result};
use crate::sparse;

/// Sectors read at once while copying.
const CHUNK_SECTORS: u64 = 128;
/// How often the map is saved while running.
const SAVE_EVERY: Duration = Duration::from_secs(30);
/// Failed reads in a row after which something that was read before is asked for, to see that
/// the drive still answers.
const DOUBT_AFTER: u32 = 64;
/// The most that is skipped at once to get away from a bad area.
const MAX_SKIP: u64 = 64 << 20;

fn failed(message: String) -> Error {
    Error::Backup(message)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    NonTried,
    /// A piece that failed as a whole and hasn't been looked at sector by sector.
    NonTrimmed,
    /// The middle of such a piece, between the first bad sector from each end.
    NonScraped,
    Bad,
    Finished,
}

impl Status {
    fn mark(self) -> char {
        match self {
            Status::NonTried => '?',
            Status::NonTrimmed => '*',
            Status::NonScraped => '/',
            Status::Bad => '-',
            Status::Finished => '+',
        }
    }

    fn from_mark(mark: &str) -> Option<Status> {
        Some(match mark {
            "?" => Status::NonTried,
            "*" => Status::NonTrimmed,
            "/" => Status::NonScraped,
            "-" => Status::Bad,
            "+" => Status::Finished,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    pub pos: u64,
    pub size: u64,
    pub status: Status,
}

impl Block {
    pub fn end(&self) -> u64 {
        self.pos + self.size
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Copying,
    Trimming,
    Scraping,
    Retrying,
    Finished,
}

impl Phase {
    fn mark(self) -> char {
        match self {
            Phase::Copying => '?',
            Phase::Trimming => '*',
            Phase::Scraping => '/',
            Phase::Retrying => '-',
            Phase::Finished => '+',
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Phase::Copying => "copying",
            Phase::Trimming => "trimming",
            Phase::Scraping => "scraping",
            Phase::Retrying => "retrying",
            Phase::Finished => "finished",
        }
    }
}

/// A map is a line for every stretch of the drive that fared alike. These are far beyond what a
/// rescue makes, and keep a file that isn't a map from filling the memory.
const MAX_MAP_BYTES: u64 = 256 << 20;
const MAX_MAP_BLOCKS: usize = 1 << 22;

/// What has become of every part of the drive. The blocks follow each other without gaps from
/// 0 to the size of the drive, and neighbours have different statuses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Map {
    blocks: Vec<Block>,
    pub current_pos: u64,
    pub phase: Phase,
    pub pass: u32,
}

impl Map {
    pub fn new(size: u64) -> Map {
        Map {
            blocks: vec![Block {
                pos: 0,
                size,
                status: Status::NonTried,
            }],
            current_pos: 0,
            phase: Phase::Copying,
            pass: 1,
        }
    }

    pub fn size(&self) -> u64 {
        self.blocks.last().map_or(0, Block::end)
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub fn total(&self, status: Status) -> u64 {
        self.blocks.iter().filter(|b| b.status == status).map(|b| b.size).sum()
    }

    /// The index of the block that has `pos` in it.
    fn index_of(&self, pos: u64) -> usize {
        self.blocks.partition_point(|b| b.end() <= pos)
    }

    pub fn set(&mut self, pos: u64, size: u64, status: Status) {
        let end = (pos + size).min(self.size());
        if pos >= end {
            return;
        }
        let first = self.index_of(pos);
        let last = self.index_of(end - 1);
        let (head, tail) = (self.blocks[first], self.blocks[last]);
        let mut with = Vec::with_capacity(3);
        if head.pos < pos {
            with.push(Block {
                pos: head.pos,
                size: pos - head.pos,
                status: head.status,
            });
        }
        with.push(Block {
            pos,
            size: end - pos,
            status,
        });
        if tail.end() > end {
            with.push(Block {
                pos: end,
                size: tail.end() - end,
                status: tail.status,
            });
        }
        let added = with.len();
        self.blocks.splice(first..=last, with);
        // join with neighbours that now say the same
        let mut at = first.saturating_sub(1);
        let mut left = added + 1;
        while left > 0 && at + 1 < self.blocks.len() {
            if self.blocks[at].status == self.blocks[at + 1].status {
                self.blocks[at].size += self.blocks[at + 1].size;
                self.blocks.remove(at + 1);
            } else {
                at += 1;
            }
            left -= 1;
        }
    }

    /// The next part with a status, going forwards from `from`, or backwards with what ends at
    /// or before it.
    pub fn next(&self, from: u64, status: Status, backwards: bool) -> Option<Block> {
        if backwards {
            let upto = self.blocks.partition_point(|b| b.pos < from);
            self.blocks[..upto]
                .iter()
                .rev()
                .find(|b| b.status == status)
                .map(|b| Block {
                    pos: b.pos,
                    size: from.min(b.end()) - b.pos,
                    status,
                })
        } else {
            let start = self.index_of(from);
            self.blocks.get(start..)?.iter().find(|b| b.status == status).map(|b| {
                let pos = from.max(b.pos);
                Block {
                    pos,
                    size: b.end() - pos,
                    status,
                }
            })
        }
    }

    pub fn to_text(&self) -> String {
        let mut text = String::from("# Mapfile. Created by freeXplorer-rs, in the format of GNU ddrescue\n");
        text.push_str("# current_pos  current_status  current_pass\n");
        text.push_str(&format!(
            "0x{:08X}     {}               {}\n",
            self.current_pos,
            self.phase.mark(),
            self.pass
        ));
        text.push_str("#      pos        size  status\n");
        for block in &self.blocks {
            text.push_str(&format!(
                "0x{:08X}  0x{:08X}  {}\n",
                block.pos,
                block.size,
                block.status.mark()
            ));
        }
        text
    }

    /// Reads a mapfile, ours or ddrescue's. It has to cover the drive from 0 without gaps.
    pub fn parse(text: &str) -> Result<Map> {
        let number = |word: &str| -> Result<u64> {
            let parsed = match word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")) {
                Some(hex) => u64::from_str_radix(hex, 16),
                None => word.parse(),
            };
            parsed.map_err(|_| failed(format!("\"{word}\" in the map isn't a number")))
        };
        let mut lines = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'));
        let status_line: Vec<&str> = lines
            .next()
            .ok_or_else(|| failed("the map is empty".into()))?
            .split_whitespace()
            .collect();
        let phase = match status_line.get(1).copied() {
            Some("?") => Phase::Copying,
            Some("*") => Phase::Trimming,
            Some("/") => Phase::Scraping,
            Some("-") => Phase::Retrying,
            Some("+") => Phase::Finished,
            _ => return Err(failed("the status line of the map isn't understood".into())),
        };
        if status_line.len() > 3 {
            return Err(failed("the status line of the map has more than it should".into()));
        }
        let current_pos = number(status_line[0])?;
        let pass = status_line.get(2).map(|w| number(w)).transpose()?.unwrap_or(1);
        let pass = u32::try_from(pass).map_err(|_| failed(format!("the map says it is on pass {pass}")))?;
        let mut blocks: Vec<Block> = Vec::new();
        for line in lines {
            let words: Vec<&str> = line.split_whitespace().collect();
            let [pos, size, mark] = words[..] else {
                return Err(failed(format!("the map has a line that isn't a block: {line}")));
            };
            let status =
                Status::from_mark(mark).ok_or_else(|| failed(format!("the map has an unknown status: {mark}")))?;
            if blocks.len() >= MAX_MAP_BLOCKS {
                return Err(failed("the map has more areas than any rescue makes".into()));
            }
            let (pos, size) = (number(pos)?, number(size)?);
            let expected = blocks.last().map_or(0, Block::end);
            if pos != expected || size == 0 || pos.checked_add(size).is_none() {
                return Err(failed(format!(
                    "the blocks of the map don't follow each other at 0x{pos:X}"
                )));
            }
            match blocks.last_mut() {
                Some(last) if last.status == status => last.size += size,
                _ => blocks.push(Block { pos, size, status }),
            }
        }
        let Some(end) = blocks.last().map(Block::end) else {
            return Err(failed("the map has no blocks".into()));
        };
        if current_pos > end {
            return Err(failed(format!(
                "the map says it is at 0x{current_pos:X}, past the 0x{end:X} it covers"
            )));
        }
        Ok(Map {
            blocks,
            current_pos,
            phase,
            pass,
        })
    }

    /// Reads and parses the mapfile at `path`.
    pub fn load(path: &Path) -> Result<Map> {
        let mut text = String::new();
        // limited while it is read, so a file that grows meanwhile is covered too
        File::open(path)?.take(MAX_MAP_BYTES + 1).read_to_string(&mut text)?;
        if text.len() as u64 > MAX_MAP_BYTES {
            return Err(failed(format!("{} is too big to be a map", path.display())));
        }
        Map::parse(&text)
    }

    /// Writes the map next to itself and then puts it in place, so that there is always a whole
    /// one.
    pub fn save(&self, path: &Path) -> Result<()> {
        let mut temporary = path.as_os_str().to_os_string();
        temporary.push(".new");
        let temporary = PathBuf::from(temporary);
        let mut file = File::create(&temporary)?;
        file.write_all(self.to_text().as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RescueOptions {
    /// How many more times bad sectors are asked for, after everything else.
    pub retries: u32,
    /// Start from the end of the drive.
    pub reverse: bool,
}

/// Where a rescue has got to.
#[derive(Debug, Clone, Copy)]
pub struct State {
    pub phase: Phase,
    pub pass: u32,
    pub position: u64,
    pub size: u64,
    pub rescued: u64,
    pub bad: u64,
    /// Parts not yet looked at sector by sector, and parts not yet tried at all.
    pub pending: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub size: u64,
    pub rescued: u64,
    pub bad: u64,
    pub bad_areas: usize,
    pub sha256: String,
    /// True if an earlier run was gone on with.
    pub resumed: bool,
}

struct Rescue<'a> {
    source: &'a dyn BlockDevice,
    image: File,
    map: Map,
    map_path: &'a Path,
    sector: u64,
    buffer: Vec<u8>,
    saved: Instant,
    failures_in_a_row: u32,
    cancel: &'a Cancel,
    progress: &'a mut dyn FnMut(&State),
}

impl Rescue<'_> {
    fn state(&self) -> State {
        State {
            phase: self.map.phase,
            pass: self.map.pass,
            position: self.map.current_pos,
            size: self.map.size(),
            rescued: self.map.total(Status::Finished),
            bad: self.map.total(Status::Bad),
            pending: self.map.total(Status::NonTried)
                + self.map.total(Status::NonTrimmed)
                + self.map.total(Status::NonScraped),
        }
    }

    /// The image reaches the disk before the map says that it has, so that a map is never ahead
    /// of its image.
    fn save(&mut self) -> Result<()> {
        self.image.sync_data()?;
        self.map.save(self.map_path)?;
        self.saved = Instant::now();
        Ok(())
    }

    fn tick(&mut self) -> Result<()> {
        if self.cancel.is_cancelled() {
            self.save()?;
            return Err(Error::Cancelled);
        }
        if self.saved.elapsed() >= SAVE_EVERY {
            self.save()?;
        }
        let state = self.state();
        (self.progress)(&state);
        Ok(())
    }

    /// Reads one piece and keeps it in the image. False if the drive couldn't give it.
    fn get(&mut self, pos: u64, size: u64) -> Result<bool> {
        self.map.current_pos = pos;
        let buffer = &mut self.buffer[..size as usize];
        if self.source.read_at(pos, buffer).is_err() {
            self.failures_in_a_row += 1;
            if self.failures_in_a_row >= DOUBT_AFTER {
                self.see_that_it_still_answers()?;
            }
            return Ok(false);
        }
        self.failures_in_a_row = 0;
        // parts that are all zeros are left as holes in the image
        if buffer.iter().any(|&b| b != 0) {
            self.image.seek(SeekFrom::Start(pos))?;
            self.image.write_all(buffer)?;
        }
        Ok(true)
    }

    /// Something that was read before is asked for again. A drive that can't give even that has
    /// most likely come unplugged, and marking the rest as bad would only be wrong.
    fn see_that_it_still_answers(&mut self) -> Result<()> {
        // or the system may answer from what it remembers of a drive that is gone
        let _ = self.source.drop_cache();
        let mut sector = vec![0u8; self.sector as usize];
        let known: Vec<u64> = self
            .map
            .blocks
            .iter()
            .filter(|b| b.status == Status::Finished)
            .map(|b| b.pos)
            .take(4)
            .collect();
        if known.iter().any(|&pos| self.source.read_at(pos, &mut sector).is_ok()) {
            self.failures_in_a_row = 0;
            return Ok(());
        }
        self.save()?;
        Err(failed(format!(
            "the drive has stopped answering (a loose cable, no power, or it has died). What was rescued is kept and the map is saved in {}: connect it again and run the same command to go on",
            self.map_path.display()
        )))
    }

    fn chunk(&self) -> u64 {
        self.sector * CHUNK_SECTORS
    }

    /// The next piece of a block to read, at most `most` long, from the end that the direction
    /// starts at. Pieces start on multiples of the sector size.
    fn piece(&self, block: Block, most: u64, backwards: bool) -> (u64, u64) {
        if backwards {
            let start = block.end().saturating_sub(most).max(block.pos);
            let aligned = start.div_ceil(self.sector) * self.sector;
            let start = if aligned < block.end() { aligned } else { start };
            (start, block.end() - start)
        } else {
            (block.pos, most.min(block.size))
        }
    }

    fn beginning(&self, backwards: bool) -> u64 {
        if backwards { self.map.size() } else { 0 }
    }

    /// One pass over what hasn't been tried. With `skipping`, a failure jumps ahead, further
    /// each time in a row.
    fn copy_pass(&mut self, backwards: bool, skipping: bool) -> Result<()> {
        let mut from = self.beginning(backwards);
        let mut skip = 0u64;
        while let Some(block) = self.map.next(from, Status::NonTried, backwards) {
            self.tick()?;
            let (pos, size) = self.piece(block, self.chunk(), backwards);
            if self.get(pos, size)? {
                self.map.set(pos, size, Status::Finished);
                skip = 0;
                from = if backwards { pos } else { pos + size };
            } else {
                self.map.set(pos, size, Status::NonTrimmed);
                if skipping {
                    skip = (skip * 2).clamp(self.chunk(), MAX_SKIP);
                }
                from = if backwards {
                    pos.saturating_sub(skip)
                } else {
                    pos + size + skip
                };
            }
        }
        Ok(())
    }

    /// Reads a failed piece sector by sector from each end until a bad sector.
    fn trim(&mut self, backwards: bool) -> Result<()> {
        let mut from = self.beginning(backwards);
        while let Some(block) = self.map.next(from, Status::NonTrimmed, backwards) {
            let (mut low, mut high) = (block.pos, block.end());
            while low < high {
                self.tick()?;
                let size = self.sector.min(high - low);
                let good = self.get(low, size)?;
                self.map
                    .set(low, size, if good { Status::Finished } else { Status::Bad });
                low += size;
                if !good {
                    break;
                }
            }
            while low < high {
                self.tick()?;
                let (pos, size) = self.piece(
                    Block {
                        pos: low,
                        size: high - low,
                        status: Status::NonTrimmed,
                    },
                    self.sector,
                    true,
                );
                let good = self.get(pos, size)?;
                self.map
                    .set(pos, size, if good { Status::Finished } else { Status::Bad });
                high = pos;
                if !good {
                    break;
                }
            }
            if low < high {
                self.map.set(low, high - low, Status::NonScraped);
            }
            from = if backwards { block.pos } else { block.end() };
        }
        Ok(())
    }

    /// Asks for every sector with a status, once.
    fn sweep(&mut self, status: Status, backwards: bool) -> Result<()> {
        let mut from = self.beginning(backwards);
        while let Some(block) = self.map.next(from, status, backwards) {
            self.tick()?;
            let (pos, size) = self.piece(block, self.sector, backwards);
            let good = self.get(pos, size)?;
            self.map
                .set(pos, size, if good { Status::Finished } else { Status::Bad });
            from = if backwards { pos } else { pos + size };
        }
        Ok(())
    }

    fn enter(&mut self, phase: Phase, pass: u32) -> Result<()> {
        self.map.phase = phase;
        self.map.pass = pass;
        self.save()?;
        self.tick()
    }

    fn run(&mut self, options: RescueOptions) -> Result<()> {
        let base = options.reverse;
        // Each phase only looks at what is still waiting for it, so a map that was saved part
        // way through, by this or by ddrescue, goes on where it was.
        if self.map.total(Status::NonTried) > 0 {
            let first = if self.map.phase == Phase::Copying {
                self.map.pass.clamp(1, 3)
            } else {
                1
            };
            for pass in first..=3 {
                self.enter(Phase::Copying, pass)?;
                // forwards, then back over what was skipped, then everything that is left
                self.copy_pass(base ^ (pass == 2), pass < 3)?;
            }
            // a resumed second or third pass may have left some that an earlier one would take
            self.copy_pass(base, false)?;
        }
        self.enter(Phase::Trimming, 1)?;
        self.trim(base)?;
        self.enter(Phase::Scraping, 1)?;
        self.sweep(Status::NonScraped, base)?;
        for retry in 1..=options.retries {
            self.enter(Phase::Retrying, retry)?;
            // turning round each time reaches some sectors that didn't answer the other way
            self.sweep(Status::Bad, base ^ (retry % 2 == 1))?;
        }
        self.enter(Phase::Finished, 1)
    }
}

/// Sees that the drive being gone on with is the one the image was made from: places that were
/// rescued, spread over it, have to read the same.
fn same_drive(source: &dyn BlockDevice, image: &mut File, map: &Map, sector: u64) -> Result<()> {
    let good: Vec<&Block> = map.blocks.iter().filter(|b| b.status == Status::Finished).collect();
    if good.is_empty() {
        return Ok(());
    }
    let (mut compared, mut drive, mut kept) = (0, vec![0u8; sector as usize], vec![0u8; sector as usize]);
    for i in 0..16 {
        let block = good[i * good.len() / 16];
        let pos = block.pos + (block.size / 2) / sector * sector;
        if pos + sector > block.end() || source.read_at(pos, &mut drive).is_err() {
            continue;
        }
        image.seek(SeekFrom::Start(pos))?;
        image.read_exact(&mut kept)?;
        if drive != kept {
            return Err(failed(format!(
                "what is on this drive at byte 0x{pos:X} isn't what was copied from there before. It is another drive, or it has been written to. Start a new image for it"
            )));
        }
        compared += 1;
    }
    if compared == 0 {
        return Err(failed(
            "none of what was rescued before can be read from the drive now. Check that it is connected and is the same one".into(),
        ));
    }
    Ok(())
}

fn hash_of(image: &mut File, cancel: &Cancel, mut read: impl FnMut(u64)) -> Result<String> {
    image.seek(SeekFrom::Start(0))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        cancel.check()?;
        let n = image.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        done += n as u64;
        read(done);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn report_text(map: Option<&Map>) -> String {
    let mut text = String::from("INCOMPLETE BACKUP: unreadable source ranges were replaced with zero bytes.\n");
    text.push_str("Do not restore this image unless you explicitly accept the missing data.\n");
    match map {
        None => text.push_str("A rescue into this image hasn't finished.\n"),
        Some(map) => {
            for block in map.blocks.iter().filter(|b| b.status != Status::Finished) {
                text.push_str(&format!("0x{:X}\t{}\tnot rescued\n", block.pos, block.size));
            }
        }
    }
    text
}

/// Rescues `source` into the image at `image`, keeping the map in `map_path`. If the map is
/// there, what it says is done isn't read again. Until everything is finished without a bad
/// sector the image is marked incomplete, so that `restore` won't take it for a whole backup.
pub fn rescue(
    source: &dyn BlockDevice,
    image_path: &Path,
    map_path: &Path,
    options: RescueOptions,
    cancel: &Cancel,
    progress: &mut dyn FnMut(&State),
) -> Result<Outcome> {
    let size = source.len();
    let sector = u64::from(source.sector_size()).max(512);
    if size == 0 {
        return Err(failed("there is nothing to read on it".into()));
    }
    let checksum = backup::checksum_path(image_path);
    let report = backup::bad_sectors_path(image_path);
    let resumed = map_path.exists();
    let map = if resumed {
        let map = Map::load(map_path)?;
        if map.size() != size {
            return Err(failed(format!(
                "the map is for a drive of {} bytes and this one has {size}",
                map.size()
            )));
        }
        if !image_path.is_file() {
            return Err(failed(format!(
                "the map says part of this was rescued, but the image {} isn't there",
                image_path.display()
            )));
        }
        map
    } else {
        for existing in [image_path, &checksum, &report] {
            if existing.exists() {
                return Err(failed(format!(
                    "{} is there already and there is no map to go on with. Choose another name",
                    existing.display()
                )));
            }
        }
        Map::new(size)
    };

    // Said before anything is read or the image is made, so that there is never an unmarked part
    // of an image. It is said in both places, so that losing the report doesn't unmark it.
    backup::write_checksum(&checksum, &backup::incomplete_mark())?;
    fs::write(&report, report_text(None))?;

    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(!resumed)
        .truncate(false)
        .open(image_path)?;
    if resumed {
        same_drive(source, &mut file, &map, sector)?;
    } else {
        sparse::mark(&file);
    }
    if file.metadata()?.len() != size {
        file.set_len(size)?;
    }

    let mut job = Rescue {
        source,
        image: file,
        map,
        map_path,
        sector,
        buffer: vec![0u8; (sector * CHUNK_SECTORS) as usize],
        saved: Instant::now(),
        failures_in_a_row: 0,
        cancel,
        progress,
    };
    job.save()?;
    job.run(options)?;

    let finished = job.state();
    let sha256 = hash_of(&mut job.image, cancel, |done| {
        (job.progress)(&State {
            position: done,
            ..finished
        })
    })?;
    let bad = size - job.map.total(Status::Finished);
    let bad_areas = job.map.blocks.iter().filter(|b| b.status == Status::Bad).count();
    let name = image_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut sums = format!("{sha256}  {name}\n");
    if bad > 0 {
        sums.push_str(&backup::incomplete_mark());
        fs::write(&report, report_text(Some(&job.map)))?;
    }
    // the image before the file that says it is whole
    job.image.sync_all()?;
    backup::write_checksum(&checksum, &sums)?;
    if bad == 0 {
        fs::remove_file(&report)?;
    }
    Ok(Outcome {
        size,
        rescued: size - bad,
        bad,
        bad_areas,
        sha256,
        resumed,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io;
    use std::sync::Mutex;

    use super::*;
    use crate::device::{Device, MemoryDevice};
    use crate::testing::random_bytes;

    const SIZE: usize = 4 << 20;

    #[derive(Default)]
    struct Trouble {
        /// Sector numbers that never answer.
        bad: Vec<u64>,
        /// Sector number -> how many more times it fails before it answers.
        flaky: HashMap<u64, u32>,
        /// After this many reads nothing answers.
        dies_after: Option<usize>,
        /// Where each read started and how long it was.
        reads: Vec<(u64, usize)>,
    }

    struct Flaky {
        data: Device,
        sector: u64,
        trouble: Mutex<Trouble>,
    }

    impl Flaky {
        fn new(sector: u64) -> (Flaky, Vec<u8>) {
            let data = random_bytes(SIZE, 7);
            let memory = MemoryDevice::new(SIZE as u64);
            memory.write_at(0, &data).unwrap();
            let flaky = Flaky {
                data: std::sync::Arc::new(memory),
                sector,
                trouble: Mutex::new(Trouble::default()),
            };
            (flaky, data)
        }

        fn trouble(&self) -> std::sync::MutexGuard<'_, Trouble> {
            self.trouble.lock().unwrap()
        }
    }

    impl BlockDevice for Flaky {
        fn name(&self) -> &str {
            "flaky"
        }
        fn len(&self) -> u64 {
            SIZE as u64
        }
        fn sector_size(&self) -> u32 {
            self.sector as u32
        }
        fn can_write(&self) -> bool {
            false
        }
        fn read_at(&self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
            let mut trouble = self.trouble();
            trouble.reads.push((offset, buf.len()));
            if trouble.dies_after.is_some_and(|n| trouble.reads.len() > n) {
                return Err(io::Error::other("no drive"));
            }
            let sectors = offset / self.sector..(offset + buf.len() as u64).div_ceil(self.sector);
            if trouble.bad.iter().any(|s| sectors.contains(s)) {
                return Err(io::Error::other("bad sector"));
            }
            let mut failing = false;
            for (sector, left) in trouble.flaky.iter_mut() {
                // a try only counts when the sector is asked for on its own
                if sectors.contains(sector) && *left > 0 {
                    failing = true;
                    if buf.len() as u64 == self.sector {
                        *left -= 1;
                    }
                }
            }
            if failing {
                return Err(io::Error::other("unsure sector"));
            }
            self.data.read_at(offset, buf)
        }
        fn write_at(&self, _: u64, _: &[u8]) -> io::Result<()> {
            Err(io::ErrorKind::PermissionDenied.into())
        }
        fn flush(&self) -> io::Result<()> {
            Ok(())
        }
    }

    struct Files {
        _dir: tempfile::TempDir,
        image: PathBuf,
        map: PathBuf,
    }

    fn files() -> Files {
        let dir = tempfile::tempdir().unwrap();
        Files {
            image: dir.path().join("disk.img"),
            map: dir.path().join("disk.map"),
            _dir: dir,
        }
    }

    fn run(source: &Flaky, at: &Files, retries: u32, reverse: bool) -> Result<Outcome> {
        let options = RescueOptions { retries, reverse };
        rescue(source, &at.image, &at.map, options, &Cancel::new(), &mut |_| {})
    }

    fn read_map(at: &Files) -> Map {
        Map::parse(&fs::read_to_string(&at.map).unwrap()).unwrap()
    }

    /// The image has what the drive has everywhere but in the sectors named, which are zeros.
    fn assert_image(at: &Files, data: &[u8], missing: &[u64], sector: usize) {
        let image = fs::read(&at.image).unwrap();
        assert_eq!(image.len(), data.len());
        for (i, (got, want)) in image.chunks(sector).zip(data.chunks(sector)).enumerate() {
            if missing.contains(&(i as u64)) {
                assert!(got.iter().all(|&b| b == 0), "sector {i}");
            } else {
                assert!(got == want, "sector {i}");
            }
        }
    }

    #[test]
    fn a_sound_drive_is_copied_whole_and_marked_complete() {
        let (source, data) = Flaky::new(512);
        let at = files();
        let done = run(&source, &at, 0, false).unwrap();
        assert_eq!((done.rescued, done.bad, done.resumed), (SIZE as u64, 0, false));
        assert_image(&at, &data, &[], 512);
        assert!(!backup::is_incomplete_backup(&at.image));
        assert_eq!(backup::read_checksum(&at.image).as_deref(), Some(done.sha256.as_str()));
        let map = read_map(&at);
        assert_eq!(map.phase, Phase::Finished);
        assert_eq!(map.total(Status::Finished), SIZE as u64);
    }

    #[test]
    fn only_the_bad_sectors_are_missing_and_the_image_says_it_is_incomplete() {
        for sector in [512, 4096] {
            let (source, data) = Flaky::new(sector);
            let last = SIZE as u64 / sector - 1;
            let bad = vec![0, 40, 41, 42, 300, 700, last];
            source.trouble().bad = bad.clone();
            let at = files();
            let done = run(&source, &at, 1, false).unwrap();
            assert_eq!(done.bad, bad.len() as u64 * sector, "{sector}");
            assert_image(&at, &data, &bad, sector as usize);
            assert!(backup::is_incomplete_backup(&at.image));
            assert_eq!(read_map(&at).total(Status::Bad), done.bad);
            let report = fs::read_to_string(backup::bad_sectors_path(&at.image)).unwrap();
            assert!(report.contains("not rescued"), "{report}");
        }
    }

    #[test]
    fn a_sector_that_answers_now_and_then_is_got_by_asking_again() {
        for (retries, lost) in [(0, 512), (5, 0)] {
            let (source, _) = Flaky::new(512);
            source.trouble().flaky.insert(100, 4);
            let at = files();
            assert_eq!(run(&source, &at, retries, false).unwrap().bad, lost, "{retries}");
        }
    }

    #[test]
    fn going_backwards_starts_at_the_end() {
        let (source, data) = Flaky::new(512);
        let at = files();
        run(&source, &at, 0, true).unwrap();
        let (first, length) = source.trouble().reads[0];
        assert_eq!(first + length as u64, SIZE as u64);
        assert_image(&at, &data, &[], 512);
    }

    #[test]
    fn a_rescue_that_was_stopped_goes_on_without_reading_again_what_it_has() {
        let (source, data) = Flaky::new(512);
        source.trouble().bad = vec![5000];
        let at = files();
        let cancel = Cancel::new();
        let stop = cancel.clone();
        let mut steps = 0;
        let err = rescue(
            &source,
            &at.image,
            &at.map,
            RescueOptions::default(),
            &cancel,
            &mut |_| {
                steps += 1;
                if steps == 20 {
                    stop.cancel();
                }
            },
        )
        .unwrap_err();
        assert!(matches!(err, Error::Cancelled), "{err}");
        let so_far = read_map(&at).total(Status::Finished);
        assert!(so_far > 0 && so_far < SIZE as u64);
        // half an image must never pass for a backup, even once the report has been tidied away
        assert!(backup::is_incomplete_backup(&at.image));
        fs::remove_file(backup::bad_sectors_path(&at.image)).unwrap();
        assert!(backup::is_incomplete_backup(&at.image));

        source.trouble().reads.clear();
        let done = run(&source, &at, 0, false).unwrap();
        assert!(done.resumed);
        assert_image(&at, &data, &[5000], 512);
        let again: u64 = source.trouble().reads.iter().map(|r| r.1 as u64).sum();
        assert!(again < SIZE as u64 - so_far + (1 << 20), "{again} read after {so_far}");
    }

    #[test]
    fn a_drive_that_stops_answering_is_not_marked_bad_to_the_end() {
        let (source, data) = Flaky::new(512);
        source.trouble().bad = (2000..2600).collect();
        source.trouble().dies_after = Some(120);
        let at = files();
        let err = run(&source, &at, 0, false).unwrap_err();
        assert!(err.to_string().contains("stopped answering"), "{err}");
        assert!(read_map(&at).total(Status::Bad) < 100 * 512);

        source.trouble().dies_after = None;
        source.trouble().bad.clear();
        run(&source, &at, 1, false).unwrap();
        assert_image(&at, &data, &[], 512);
        assert!(!backup::is_incomplete_backup(&at.image));
    }

    #[test]
    fn another_drive_is_not_copied_into_the_same_image() {
        let (source, _) = Flaky::new(512);
        let at = files();
        run(&source, &at, 0, false).unwrap();
        let (other, _) = Flaky::new(512);
        other.data.read_at(0, &mut [0u8; 512]).unwrap();
        let other = Flaky {
            data: std::sync::Arc::new(MemoryDevice::new(SIZE as u64)),
            ..other
        };
        let before = fs::read(&at.image).unwrap();
        let err = run(&other, &at, 0, false).unwrap_err();
        assert!(err.to_string().contains("another drive"), "{err}");
        assert_eq!(fs::read(&at.image).unwrap(), before);
    }

    #[test]
    fn an_image_without_a_map_is_never_written_over() {
        let (source, _) = Flaky::new(512);
        let at = files();
        fs::write(&at.image, b"something else").unwrap();
        assert!(run(&source, &at, 0, false).is_err());
        assert_eq!(fs::read(&at.image).unwrap(), b"something else");
    }

    #[test]
    fn the_map_is_read_back_and_one_from_ddrescue_is_understood() {
        let mut map = Map::new(0x12000);
        map.set(0x800, 0x1000, Status::Bad);
        map.set(0x1000, 0x800, Status::Finished);
        map.set(0x4000, 0x200, Status::NonTrimmed);
        assert_eq!(map.blocks().len(), 6);
        assert_eq!(Map::parse(&map.to_text()).unwrap(), map);
        map.set(0, 0x12000, Status::Finished);
        assert_eq!(map.blocks().len(), 1);

        let theirs = "# Mapfile. Created by GNU ddrescue version 1.28\n\
            # current_pos  current_status  current_pass\n\
            0x00120000     ?               1\n\
            #      pos        size  status\n\
            0x00000000  0x00117000  +\n\
            0x00117000  0x00000200  -\n\
            0x00117200  0x00000400  /\n\
            0x00117600  0x00008A00  ?\n";
        let map = Map::parse(theirs).unwrap();
        assert_eq!(map.size(), 0x120000);
        assert_eq!(map.total(Status::Bad), 0x200);
        assert!(Map::parse("0 ? 1\n0x0 0x10 +\n0x20 0x10 +\n").is_err());
        // what is said about the progress has to make sense as well
        assert!(Map::parse("0x10 ? 1\n0x0 0x10 +\n").is_ok(), "at the very end");
        for status in ["0x11 ? 1", "0 ? 4294967296", "0 ? 1 2", "0 ?x", "0", "x ? 1"] {
            assert!(Map::parse(&format!("{status}\n0x0 0x10 +\n")).is_err(), "{status}");
        }
        assert!(Map::parse("0 ? 1\n0x0 0xFFFFFFFFFFFFFFFF +\n0xFFFFFFFFFFFFFFFF 2 -\n").is_err());
    }

    #[test]
    fn looking_for_the_next_block_works_from_both_ends() {
        let mut map = Map::new(100);
        map.set(20, 10, Status::Bad);
        map.set(60, 10, Status::Bad);
        let found = |from, backwards| map.next(from, Status::Bad, backwards).map(|b| (b.pos, b.end()));
        assert_eq!(found(0, false), Some((20, 30)));
        assert_eq!(found(25, false), Some((25, 30)));
        assert_eq!(found(30, false), Some((60, 70)));
        assert_eq!(found(70, false), None);
        assert_eq!(found(100, true), Some((60, 70)));
        assert_eq!(found(65, true), Some((60, 65)));
        assert_eq!(found(60, true), Some((20, 30)));
        assert_eq!(found(20, true), None);
    }
}
