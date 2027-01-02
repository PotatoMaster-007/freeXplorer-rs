use fx_core::fatx::{Flavor, FsckReport, Proposal, ProposalKind, Repairs, Severity};
use fx_core::size;
use fx_core::usb::{ConfiguredBy, UsbHeader};
use fx_core::xbox360::scanner::{self, DetectedPartition, DriveKind, DriveScan};
use fx_core::xbox360::security::{self, SecuritySector};

use super::read_line;
use crate::args::Args;
use crate::json::Json;
use crate::target::{Session, Target, TargetOptions, describe, split_partition};
use crate::{CliError, Context, Outcome, say};

pub fn list(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &[])?;
    a.reject_unknown(&["scan", "json"])?;

    let disks = fx_platform::list_disks();
    if a.has("json") {
        say!(ctx, "{}", list_json(&disks, a.has("scan")).pretty());
        return Ok(0);
    }
    if disks.is_empty() {
        say!(ctx, "No physical disks found.");
        return Ok(0);
    }

    let elevated = fx_platform::is_elevated();
    for d in &disks {
        let note = if d.is_system {
            "  [system disk]"
        } else if d.has_volumes {
            "  [has file systems mounted]"
        } else {
            ""
        };
        say!(ctx, "{}", disk_line(d, note));
        if let Some(hint) = d.sectors_hint() {
            say!(ctx, "        {hint}");
        }

        if a.has("scan") && elevated && !d.is_system {
            match fx_platform::open_disk(d, false)
                .map_err(Into::into)
                .and_then(|dev| scanner::scan(dev.as_ref()))
            {
                Ok(scan) => say!(ctx, "        {}", describe(scan.kind)),
                Err(err) => say!(ctx, "        couldn't read it: {err}"),
            }
        }
    }
    if a.has("scan") && !elevated {
        say!(
            ctx,
            "\nRun this from an administrator prompt (or with sudo) to look inside the disks."
        );
    } else if !a.has("scan") {
        say!(
            ctx,
            "\nUse \"info disk:N\" to see what's on one, from an administrator prompt (or with sudo)."
        );
    }
    Ok(0)
}

/// What `list --json` prints. Disks are only looked into with `--scan` and the rights to do it.
fn list_json(disks: &[fx_platform::DiskInfo], wanted: bool) -> Json {
    let elevated = fx_platform::is_elevated();
    let scanning = wanted && elevated;
    let disks: Vec<Json> = disks
        .iter()
        .map(|d| {
            let (mut kind, mut error) = (None, None);
            if scanning && !d.is_system {
                match fx_platform::open_disk(d, false)
                    .map_err(Into::into)
                    .and_then(|dev| scanner::scan(dev.as_ref()))
                {
                    Ok(scan) => kind = Some(kind_code(scan.kind)),
                    Err(err) => error = Some(err.to_string()),
                }
            }
            Json::Object(vec![
                ("target", format!("disk:{}", d.id).into()),
                ("path", d.path.to_string().into()),
                ("model", d.model.as_str().into()),
                ("bus", d.bus.as_str().into()),
                ("removable", d.removable.into()),
                ("size_bytes", d.length.into()),
                ("sector_size", u64::from(d.sector_size).into()),
                ("physical_sector_size", u64::from(d.physical_sector_size).into()),
                ("system_disk", d.is_system.into()),
                ("mounted_file_systems", d.has_volumes.into()),
                ("kind", kind.into()),
                ("error", error.into()),
            ])
        })
        .collect();
    Json::Object(vec![
        ("elevated", elevated.into()),
        ("scanned", scanning.into()),
        ("disks", Json::Array(disks)),
    ])
}

/// The names scripts can rely on for what a drive turned out to be.
fn kind_code(kind: DriveKind) -> &'static str {
    match kind {
        DriveKind::Xbox360Drive => "hard_drive",
        DriveKind::SinglePartition => "partition_image",
        DriveKind::MemoryUnit => "memory_unit",
        DriveKind::Devkit => "devkit",
        DriveKind::UsbDrive => "usb_drive",
        DriveKind::Unknown => "unknown",
    }
}

/// A line of `list`: what the disk is, how it is addressed, and the notes about it.
fn disk_line(d: &fx_platform::DiskInfo, note: &str) -> String {
    format!("disk:{:<3} {}  {}{note}", d.id, d.display(), d.sectors_text())
}

pub fn info(args: &[String], ctx: &mut Context) -> Outcome {
    let a = Args::parse(args, &TargetOptions::values(&[]))?;
    a.reject_unknown(&TargetOptions::known(&["usage", "find-volumes", "json"]))?;
    let spec = a.require(0, "target (disk:N, an image file or a USB drive's folder)")?;
    let opts = TargetOptions::from_args(&a)?;

    let target = Target::open_with(spec, false, false, &opts)?;
    let scan = scanner::scan(target.device.as_ref())?;

    if a.has("json") {
        let json = info_json(&target, &scan, a.has("usage"), a.has("find-volumes"))?;
        say!(ctx, "{}", json.pretty());
        return Ok(0);
    }

    say!(ctx, "{}", target.description);
    if let Some(disk) = &target.disk {
        say!(ctx, "  {}", disk.sectors_text());
        if let Some(hint) = disk.sectors_hint() {
            say!(ctx, "  {hint}");
        }
    }
    say!(
        ctx,
        "  {}, {} visible to the console{}",
        describe(scan.kind),
        size::format(scan.visible_length),
        if scan.has_security_sector {
            ", security sector present"
        } else {
            ""
        }
    );
    if let Some(sector) = security::read(target.device.as_ref())? {
        say_security(ctx, &sector);
    }
    if let Some(header) = &target.usb_header {
        say_usb(ctx, header);
    }
    if scan.bad_storage {
        say!(
            ctx,
            "  Formatted for Bad Storage: Content runs to the end of the drive, past what the security sector declares."
        );
    }
    say!(ctx);

    if a.has("find-volumes") {
        find_volumes(ctx, &target)?;
    }

    if scan.partitions.is_empty() || (target.usb && scan.kind == DriveKind::Unknown) {
        if target.usb {
            say!(
                ctx,
                "  No volume is where a console puts one on a USB drive. If the drive has any, \"info --find-volumes\" shows where they are."
            );
        } else {
            say!(
                ctx,
                "  Nothing recognisable here. If this is a blank drive, \"format\" can lay out the Xbox 360 partitions."
            );
        }
        return Ok(0);
    }

    say!(
        ctx,
        "  {:<10} {:<22} {:<14} {:<10} state",
        "id",
        "name",
        "offset",
        "size"
    );
    for p in &scan.partitions {
        let state = inspect(&target, p, a.has("usage")).text();
        say!(
            ctx,
            "  {:<10} {:<22} {:<14} {:<10} {}",
            p.id(),
            p.name(),
            format!("0x{:X}", p.offset()),
            size::format(p.length()),
            state
        );
    }
    Ok(0)
}

/// What the security sector says the drive is.
fn say_security(ctx: &mut Context, sector: &SecuritySector) {
    let shown = |text: &str| {
        if text.is_empty() {
            "(blank)".to_string()
        } else {
            text.to_string()
        }
    };
    // what the drive says about itself: nothing vouches for it, the signature included
    say!(ctx, "  security sector:");
    say!(
        ctx,
        "    (as read from the drive, only the logo is checked against its hash)"
    );
    say!(ctx, "    model     {}", shown(&sector.model));
    say!(ctx, "    firmware  {}", shown(&sector.firmware));
    say!(ctx, "    serial    {}", shown(&sector.serial));
    say!(
        ctx,
        "    sectors   {} ({})",
        sector.claimed_length / 512,
        size::format(sector.claimed_length)
    );
    let logo = match &sector.logo {
        Some(logo) => format!(
            "{} bytes{}, {} the hash the sector keeps",
            logo.length,
            if logo.is_png { " (PNG)" } else { "" },
            if logo.matches { "has" } else { "does not have" }
        ),
        None => "none".to_string(),
    };
    say!(ctx, "    logo      {logo}");
    say!(ctx, "    logo hash {}", security::hex(&sector.logo_hash));
    let signature = if sector.signature.iter().all(|&b| b == 0) {
        "none".to_string()
    } else {
        format!(
            "256 bytes starting {}, not checked",
            security::hex(&sector.signature[..8])
        )
    };
    say!(ctx, "    signature {signature}");
}

/// What a USB drive's `Data0000` says. The signature over it isn't checked.
fn say_usb(ctx: &mut Context, header: &UsbHeader) {
    let by = match header.configured_by() {
        ConfiguredBy::Console => "an Xbox 360 console",
        ConfiguredBy::Microsoft => "Microsoft, before it was sold",
        ConfiguredBy::Unknown => "unknown",
    };
    say!(
        ctx,
        "  set up by {by} (certificate size 0x{:X})",
        header.certificate_size
    );
    say!(ctx, "    device ID  {}", header.device_id_hex());
    say!(
        ctx,
        "    speeds     read {} KB/s, write {} KB/s, as written when it was set up",
        header.read_speed,
        header.write_speed
    );
}

/// Says where every volume signature on the drive is. It reads all of the drive.
fn find_volumes(ctx: &mut Context, target: &Target) -> Outcome {
    say!(
        ctx,
        "Looking for volumes in all of {} (this reads all of it)...",
        size::format(target.device.len())
    );
    let found = scanner::find_volumes(target.device.as_ref(), |_, _| {})?;
    if found.is_empty() {
        say!(ctx, "  No XTAF or FATX signature anywhere.");
    }
    for (offset, flavor) in &found {
        let kind = if *flavor == Flavor::Xbox360 { "XTAF" } else { "FATX" };
        say!(ctx, "  0x{offset:<10X} {kind}");
    }
    say!(ctx);
    Ok(0)
}

fn info_json(target: &Target, scan: &DriveScan, usage: bool, find: bool) -> Result<Json, CliError> {
    let volumes = if find {
        let found = scanner::find_volumes(target.device.as_ref(), |_, _| {})?;
        let found = found.iter().map(|(offset, flavor)| {
            Json::Object(vec![
                ("offset", (*offset).into()),
                ("format", format_of(*flavor).into()),
            ])
        });
        Json::Array(found.collect())
    } else {
        Json::Null
    };
    // the same rule as the text: nothing is made of partitions on a USB drive that wasn't recognised
    let listed = !(target.usb && scan.kind == DriveKind::Unknown);
    let partitions = scan.partitions.iter().filter(|_| listed).map(|p| {
        let state = inspect(target, p, usage);
        Json::Object(vec![
            ("id", p.id().into()),
            ("name", p.name().into()),
            ("offset", p.offset().into()),
            ("size_bytes", p.length().into()),
            ("state", state.state.into()),
            ("format", state.format.into()),
            ("cluster_bytes", state.cluster_bytes.into()),
            ("fat_bits", state.fat_bits.into()),
            ("label", state.label.into()),
            ("used_bytes", state.used_bytes.into()),
            ("total_bytes", state.total_bytes.into()),
            ("error", state.error.into()),
            ("read_only", state.read_only.into()),
            ("read_only_reason", state.read_only_reason.map(str::to_string).into()),
        ])
    });
    Ok(Json::Object(vec![
        ("target", target.description.as_str().into()),
        (
            "sector_size",
            target.disk.as_ref().map(|d| u64::from(d.sector_size)).into(),
        ),
        (
            "physical_sector_size",
            target.disk.as_ref().map(|d| u64::from(d.physical_sector_size)).into(),
        ),
        ("kind", kind_code(scan.kind).into()),
        ("visible_bytes", scan.visible_length.into()),
        ("security_sector", scan.has_security_sector.into()),
        ("bad_storage", scan.bad_storage.into()),
        ("security", security_json(security::read(target.device.as_ref())?)),
        ("usb", usb_json(target.usb_header.as_ref())),
        ("volumes_found", volumes),
        ("partitions", Json::Array(partitions.collect())),
    ]))
}

fn security_json(sector: Option<SecuritySector>) -> Json {
    let Some(sector) = sector else { return Json::Null };
    let logo = match &sector.logo {
        Some(logo) => Json::Object(vec![
            ("bytes", logo.length.into()),
            ("png", logo.is_png.into()),
            ("matches_hash", logo.matches.into()),
        ]),
        None => Json::Null,
    };
    Json::Object(vec![
        ("model", sector.model.into()),
        ("firmware", sector.firmware.into()),
        ("serial", sector.serial.into()),
        ("sectors", (sector.claimed_length / 512).into()),
        ("claimed_bytes", sector.claimed_length.into()),
        ("logo_hash", security::hex(&sector.logo_hash).into()),
        ("logo", logo),
        ("signature", security::hex(&sector.signature).into()),
        ("signature_checked", false.into()),
    ])
}

fn usb_json(header: Option<&UsbHeader>) -> Json {
    let Some(header) = header else { return Json::Null };
    let by = match header.configured_by() {
        ConfiguredBy::Console => "console",
        ConfiguredBy::Microsoft => "microsoft",
        ConfiguredBy::Unknown => "unknown",
    };
    Json::Object(vec![
        ("configured_by", by.into()),
        ("certificate_size", header.certificate_size.into()),
        ("device_id", header.device_id_hex().into()),
        ("data_bytes", header.data_length.into()),
        ("read_speed_kb_s", u32::from(header.read_speed).into()),
        ("write_speed_kb_s", u32::from(header.write_speed).into()),
    ])
}

fn format_of(flavor: Flavor) -> &'static str {
    if flavor == Flavor::Xbox360 { "XTAF" } else { "FATX" }
}

/// What could be made of one partition, for both ways of saying it.
#[derive(Default)]
struct PartitionState {
    /// "ok", "not_fatx", "unformatted" or "damaged"
    state: &'static str,
    format: Option<&'static str>,
    cluster_bytes: Option<u64>,
    fat_bits: Option<u64>,
    label: Option<String>,
    used_bytes: Option<u64>,
    total_bytes: Option<u64>,
    error: Option<String>,
    /// A console cache with a volume in it, or a volume that is never written.
    read_only: bool,
    /// Why, for a volume that is never written.
    read_only_reason: Option<&'static str>,
}

impl PartitionState {
    fn text(&self) -> String {
        match self.state {
            "not_fatx" => "console cache, not FATX".into(),
            "unformatted" => "empty or not formatted".into(),
            "damaged" => format!("looks damaged ({})", self.error.as_deref().unwrap_or_default()),
            _ => {
                let mut text = format!(
                    "{}, {} KB clusters, FAT{}",
                    self.format.unwrap_or_default(),
                    self.cluster_bytes.unwrap_or_default() / 1024,
                    self.fat_bits.unwrap_or_default()
                );
                if let Some(label) = &self.label {
                    text += &format!(", \"{label}\"");
                }
                if let (Some(used), Some(total)) = (self.used_bytes, self.total_bytes) {
                    text += &format!(", {} used of {}", size::format(used), size::format(total));
                }
                if self.read_only {
                    let why = self.read_only_reason.unwrap_or("console cache");
                    text += &format!(", read-only ({why})");
                }
                text
            }
        }
    }
}

fn inspect(target: &Target, p: &DetectedPartition, with_usage: bool) -> PartitionState {
    let only = |state| PartitionState {
        state,
        ..PartitionState::default()
    };
    if !p.can_mount() {
        return only(if p.spec.is_fatx() { "unformatted" } else { "not_fatx" });
    }
    let described = (|| -> fx_core::Result<PartitionState> {
        let mut vol = scanner::open_partition(&target.device, p, false)?;
        let mut state = PartitionState {
            state: "ok",
            format: Some(format_of(vol.flavor())),
            cluster_bytes: Some(vol.cluster_size() as u64),
            fat_bits: Some(vol.geometry().fat_entry_size as u64 * 8),
            label: vol.label()?.filter(|l| !l.is_empty()),
            read_only_reason: vol.read_only_reason(),
            ..PartitionState::default()
        };
        if with_usage {
            vol.scan_free_space(|_| {})?;
            state.used_bytes = Some(vol.total_bytes() - vol.free_bytes());
            state.total_bytes = Some(vol.total_bytes());
        }
        Ok(state)
    })();
    let mut state = described.unwrap_or_else(|err| PartitionState {
        error: Some(err.to_string()),
        ..only("damaged")
    });
    state.read_only = p.read_only() || state.read_only_reason.is_some();
    state
}

/// How the questions of a repair get answered.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Answers {
    /// by asking
    Ask,
    /// yes to everything, except releasing leaked clusters
    Yes,
    /// no to everything, which shows what would be asked
    No,
    /// yes to what is safe to say yes to, and nothing else
    Auto,
}

impl Answers {
    fn from_args(a: &Args, fix: bool) -> Result<Answers, CliError> {
        let given: Vec<(&str, Answers)> = [("yes", Answers::Yes), ("no", Answers::No), ("auto", Answers::Auto)]
            .into_iter()
            .filter(|(name, _)| a.has(name))
            .collect();
        match given.as_slice() {
            [] => Ok(Answers::Ask),
            [(_, how)] if fix => Ok(*how),
            [(name, _)] => Err(CliError::Usage(format!("--{name} goes with --fix"))),
            _ => Err(CliError::Usage("use only one of --yes, --no and --auto".into())),
        }
    }
}

pub fn fsck(args: &[String], ctx: &mut Context) -> Outcome {
    // here -f is what it is for fsck.fatx, not --force
    let a = Args::parse_with(args, &TargetOptions::values(&[]), &[('f', "no-fat")])?;
    a.reject_unknown(&TargetOptions::known(&[
        "fix",
        "no-fat",
        "allow-pc-disk",
        "yes",
        "no",
        "auto",
        "json",
    ]))?;
    let spec = a.require(0, "target")?;
    let opts = TargetOptions::from_args(&a)?;
    let (partition, _) = split_partition(a.positional.get(1..).unwrap_or_default());
    let fix = a.has("fix");
    let no_fat = a.has("no-fat");
    if no_fat && fix {
        return Err(CliError::Usage(
            "--no-fat is for looking at a volume whose FAT is damaged, nothing can be safely put right without it. \
             Leave --fix out."
                .into(),
        ));
    }
    let answers = Answers::from_args(&a, fix)?;
    let json = a.has("json");
    if json && fix && answers == Answers::Ask {
        return Err(CliError::Usage(
            "--json with --fix needs --yes, --no or --auto, since it can't stop to ask".into(),
        ));
    }

    let mut session = Session::open_for_fsck(spec, partition.as_deref(), fix, a.has("allow-pc-disk"), &opts)?;
    if json {
        return fsck_json(ctx, &mut session, fix, answers, no_fat);
    }
    opts.announce(ctx, fix);
    say!(
        ctx,
        "checking {} ({})...",
        session.partition.name(),
        size::format(session.partition.length())
    );
    let report = check(&mut session, no_fat)?;
    show_issues(ctx, &report);
    show_totals(ctx, &report);
    if no_fat {
        say!(
            ctx,
            "The FAT wasn't checked: chains, sizes against chains, shared and leaked clusters weren't looked at."
        );
    }

    if !fix {
        if report.errors() > 0 {
            say!(
                ctx,
                "The volume has real damage. Copy your files off before doing anything else to it."
            );
            return Ok(1);
        }
        if report.warnings() > 0 {
            if no_fat {
                say!(ctx, "No damage found in the folders, but there are warnings.");
            } else {
                say!(ctx, "No damage, but there are warnings. --fix can go through them.");
            }
        } else if no_fat {
            say!(ctx, "Nothing wrong found in the folders.");
        } else {
            say!(ctx, "Clean.");
        }
        return Ok(0);
    }

    if report.is_clean() {
        say!(ctx, "Clean.");
        return Ok(0);
    }

    say!(ctx);
    say!(ctx, "repairing...");
    let mut noticed = false;
    let repairs = session
        .volume
        .repair(|proposal| answer(ctx, answers, proposal, &mut noticed), |_| {});
    let repairs = session.volume.finish_writes(repairs)?;
    show_repairs(ctx, &repairs);

    say!(ctx);
    say!(ctx, "checking again...");
    show_issues(ctx, &repairs.after);
    show_totals(ctx, &repairs.after);
    if repairs.after.errors() > 0 {
        say!(
            ctx,
            "The volume still has damage. Copy your files off before doing anything else to it."
        );
        return Ok(1);
    }
    if repairs.after.warnings() > 0 {
        say!(
            ctx,
            "No damage left. What is still listed isn't something this tool changes by itself."
        );
    } else {
        say!(ctx, "Clean.");
    }
    Ok(0)
}

/// The whole check, or the one that leaves the FAT alone.
fn check(session: &mut Session, no_fat: bool) -> Result<FsckReport, CliError> {
    Ok(if no_fat {
        session.volume.check_without_fat(|_| {})?
    } else {
        session.volume.check(false, |_| {})?
    })
}

/// `fsck --json`: the same check and the same repairs, said once, at the end.
fn fsck_json(ctx: &mut Context, session: &mut Session, fix: bool, answers: Answers, no_fat: bool) -> Outcome {
    let report = check(session, no_fat)?;
    let mut proposals = Vec::new();
    let repairs = if fix && !report.is_clean() {
        let repairs = session.volume.repair(
            |proposal| {
                // With nobody to ask, the other ways out of a problem aren't taken
                if proposal.alternative && matches!(answers, Answers::No | Answers::Auto) {
                    return false;
                }
                let applied = automatic(answers, proposal);
                proposals.push(Json::Object(vec![
                    ("kind", proposal_code(proposal.kind).into()),
                    ("path", proposal.path.as_str().into()),
                    ("problem", proposal.problem.as_str().into()),
                    ("question", proposal.question.as_str().into()),
                    ("safe", proposal.safe.into()),
                    ("alternative", proposal.alternative.into()),
                    ("accepted", applied.into()),
                ]));
                applied
            },
            |_| {},
        );
        let repairs = session.volume.finish_writes(repairs)?;
        Some(repairs)
    } else {
        None
    };

    let now = repairs.as_ref().map_or(&report, |r| &r.after);
    let result = if now.errors() > 0 {
        "errors"
    } else if now.warnings() > 0 {
        "warnings"
    } else {
        "clean"
    };
    let repair = repairs.as_ref().map(|r| {
        let taken: Vec<Json> = r.taken_out.iter().map(|t| t.path.to_string().into()).collect();
        let notes: Vec<Json> = r.notes.iter().map(|n| n.as_str().into()).collect();
        Json::Object(vec![
            ("fixed", r.fixed.into()),
            ("declined", r.declined.into()),
            ("not_offered", r.not_offered.into()),
            ("freed_clusters", r.freed_clusters.into()),
            ("moved_clusters", r.moved_clusters.into()),
            ("moved_files", r.moved_files.into()),
            ("moved_to", r.moved_to.clone().into()),
            ("taken_out", Json::Array(taken)),
            ("note", r.note.clone().into()),
            ("notes", Json::Array(notes)),
            ("proposals", Json::Array(std::mem::take(&mut proposals))),
            ("before", Json::Object(report_fields(&r.before))),
        ])
    });

    let mut fields = vec![
        (
            "partition",
            Json::Object(vec![
                ("id", session.partition.id().into()),
                ("name", session.partition.name().into()),
                ("size_bytes", session.partition.length().into()),
            ]),
        ),
        ("result", result.into()),
    ];
    fields.extend(report_fields(now));
    fields.push(("repair", repair.into()));
    let errors = now.errors();
    say!(ctx, "{}", Json::Object(fields).pretty());
    Ok(if errors > 0 { 1 } else { 0 })
}

/// The counts and the findings of a check. The list of findings can be cut short on a very
/// damaged volume, the counts of errors and warnings can't.
fn report_fields(report: &FsckReport) -> Vec<(&'static str, Json)> {
    let issues = report.issues.iter().map(|issue| {
        Json::Object(vec![
            ("severity", severity_name(issue.severity).into()),
            ("message", issue.message.as_str().into()),
        ])
    });
    vec![
        ("errors", report.errors().into()),
        ("warnings", report.warnings().into()),
        ("directories", report.directories.into()),
        ("files", report.files.into()),
        ("file_bytes", report.file_bytes.into()),
        ("used_clusters", report.used_clusters.into()),
        ("fat_checked", (!report.fat_skipped).into()),
        ("issues", Json::Array(issues.collect())),
    ]
}

fn severity_name(severity: Severity) -> &'static str {
    match severity {
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Error => "error",
    }
}

fn proposal_code(kind: ProposalKind) -> String {
    // the name of the variant, in the way the other codes are written
    let mut code = String::new();
    for c in format!("{kind:?}").chars() {
        if c.is_ascii_uppercase() && !code.is_empty() {
            code.push('_');
        }
        code.push(c.to_ascii_lowercase());
    }
    code
}

/// What a repair is answered when nobody is asked.
fn automatic(how: Answers, proposal: &Proposal) -> bool {
    match how {
        // releasing leaked clusters loses what is in them, so yes to everything doesn't say yes to it
        Answers::Yes => proposal.kind != ProposalKind::FreeLeakedChains,
        Answers::Auto => proposal.safe && !proposal.alternative,
        Answers::No | Answers::Ask => false,
    }
}

fn show_issues(ctx: &mut Context, report: &FsckReport) {
    for issue in &report.issues {
        let severity = severity_name(issue.severity);
        say!(ctx, "  {severity:<7} {}", issue.message);
    }
}

fn show_totals(ctx: &mut Context, report: &FsckReport) {
    if report.fat_skipped {
        // which clusters are in use is what the FAT says, so that isn't counted
        say!(
            ctx,
            "{} folders, {} files, {} of data",
            report.directories,
            report.files,
            size::format(report.file_bytes)
        );
        return;
    }
    say!(
        ctx,
        "{} folders, {} files, {} of data, {} clusters in use",
        report.directories,
        report.files,
        size::format(report.file_bytes),
        report.used_clusters
    );
}

fn show_repairs(ctx: &mut Context, repairs: &Repairs) {
    let problems = |n: u64| if n == 1 { "problem" } else { "problems" };
    if repairs.fixed == 0 && repairs.declined == 0 && repairs.notes.is_empty() {
        say!(ctx, "Nothing was found that this tool can repair.");
    } else {
        say!(
            ctx,
            "put right {} {}, left {} {} as {}",
            repairs.fixed,
            problems(repairs.fixed),
            repairs.declined,
            problems(repairs.declined),
            if repairs.declined == 1 { "it was" } else { "they were" }
        );
    }
    if let Some(folder) = &repairs.moved_to
        && repairs.moved_files > 0
    {
        say!(
            ctx,
            "moved {} leaked cluster{} into {} file{} in {folder} (FILE000 and so on)",
            repairs.moved_clusters,
            if repairs.moved_clusters == 1 { "" } else { "s" },
            repairs.moved_files,
            if repairs.moved_files == 1 { "" } else { "s" }
        );
    }
    if !repairs.taken_out.is_empty() {
        say!(
            ctx,
            "took out {} folder{} that couldn't be read",
            repairs.taken_out.len(),
            if repairs.taken_out.len() == 1 { "" } else { "s" }
        );
        for taken in &repairs.taken_out {
            say!(ctx, "  {}", taken.path);
        }
        if let Some(note) = &repairs.note {
            say!(
                ctx,
                "what they held is in files next to a note that says which folder was which: {note}"
            );
        }
    }
    if repairs.freed_clusters > 0 {
        say!(ctx, "released {} clusters", repairs.freed_clusters);
    }
    for note in &repairs.notes {
        say!(ctx, "  note    {note}");
    }
}

/// Says what is wrong and what would be done, and what the answer is.
fn answer(ctx: &mut Context, how: Answers, proposal: &Proposal, noticed: &mut bool) -> bool {
    // With nobody to ask, the other ways out of a problem aren't taken
    if proposal.alternative && matches!(how, Answers::No | Answers::Auto) {
        return false;
    }
    if !*noticed {
        *noticed = true;
        say!(
            ctx,
            "Repairs change the volume. If it matters, back it up first, or try this with --diff FILE to see what it would do."
        );
    }
    if !proposal.alternative {
        say!(ctx);
        if proposal.path.is_empty() {
            say!(ctx, "  {}", proposal.problem);
        } else {
            say!(ctx, "  {}: {}", proposal.path, proposal.problem);
        }
    }

    let hint = if proposal.safe { "[Y/n]" } else { "[y/N]" };
    let decided = |ctx: &mut Context, yes: bool, why: &str| {
        say!(
            ctx,
            "  {} {hint} {}{why}",
            proposal.question,
            if yes { "y" } else { "n" }
        );
        yes
    };
    let yes = automatic(how, proposal);
    match how {
        Answers::Yes if !yes => decided(ctx, false, " (--yes never releases leaked clusters)"),
        Answers::Yes => decided(ctx, yes, " (--yes)"),
        Answers::No => decided(ctx, yes, " (--no)"),
        Answers::Auto => decided(ctx, yes, " (--auto)"),
        Answers::Ask => loop {
            let _ = write!(ctx.out, "  {} {hint} ", proposal.question);
            let _ = ctx.out.flush();
            let Some(line) = read_line(ctx) else {
                say!(ctx);
                say!(ctx, "  no answer, left as it is");
                return false;
            };
            match line.trim().to_ascii_lowercase().as_str() {
                "" => return proposal.safe,
                "y" | "yes" => return true,
                "n" | "no" => return false,
                _ => say!(ctx, "  Answer y or n."),
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use fx_platform::DiskInfo;

    use super::*;

    fn disk(logical: u32, physical: u32) -> DiskInfo {
        DiskInfo {
            id: "sdb".into(),
            path: "/dev/sdb".into(),
            length: 250_059_350_016,
            sector_size: logical,
            physical_sector_size: physical,
            model: "ST9250315AS".into(),
            serial: String::new(),
            bus: "USB".into(),
            removable: true,
            has_volumes: false,
            is_system: false,
        }
    }

    fn proposal(kind: ProposalKind, safe: bool, alternative: bool) -> Proposal {
        Proposal {
            kind,
            path: String::new(),
            problem: "3 clusters belong to nothing".into(),
            question: "Do it?".into(),
            safe,
            alternative,
        }
    }

    /// What comes back from answering a question, and what was said.
    fn answered(how: Answers, input: &str, proposal: &Proposal) -> (bool, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut stdin = std::io::Cursor::new(input.as_bytes().to_vec());
        let mut ctx = Context {
            out: &mut out,
            err: &mut err,
            input: &mut stdin,
            cancel: fx_core::copy::Cancel::new(),
        };
        let yes = answer(&mut ctx, how, proposal, &mut false);
        (yes, String::from_utf8_lossy(&out).into_owned())
    }

    #[test]
    fn yes_never_releases_leaked_clusters_even_when_asked_to_say_yes_to_everything() {
        let release = proposal(ProposalKind::FreeLeakedChains, false, true);
        let (yes, said) = answered(Answers::Yes, "", &release);
        assert!(!yes);
        assert!(said.contains("--yes never releases leaked clusters"), "{said}");
        // but it does say yes to the rest, the ones that lose something included
        let trim = proposal(ProposalKind::TrimChain, false, false);
        assert!(answered(Answers::Yes, "", &trim).0);
        // and the answer given by hand is still the user's to give
        assert!(answered(Answers::Ask, "y\n", &release).0);
    }

    #[test]
    fn auto_says_yes_only_to_what_is_safe_and_never_to_another_way_out() {
        let safe = proposal(ProposalKind::CutChain, true, false);
        let loses = proposal(ProposalKind::TrimChain, false, false);
        let other = proposal(ProposalKind::RemoveEntry, true, true);
        assert!(answered(Answers::Auto, "", &safe).0);
        assert!(!answered(Answers::Auto, "", &loses).0);
        let (yes, said) = answered(Answers::Auto, "", &other);
        assert!(!yes);
        assert!(said.is_empty(), "alternatives aren't even listed: {said}");
    }

    #[test]
    fn the_default_answer_follows_whether_the_fix_is_safe() {
        let safe = proposal(ProposalKind::CutChain, true, false);
        let loses = proposal(ProposalKind::TrimChain, false, false);
        let (yes, said) = answered(Answers::Ask, "\n", &safe);
        assert!(yes);
        assert!(said.contains("[Y/n]"), "{said}");
        let (yes, said) = answered(Answers::Ask, "\n", &loses);
        assert!(!yes);
        assert!(said.contains("[y/N]"), "{said}");
        // what is typed wins over the default, in either case, and capitals don't matter
        assert!(!answered(Answers::Ask, "N\n", &safe).0);
        assert!(answered(Answers::Ask, "YES\n", &loses).0);
    }

    #[test]
    fn list_says_how_each_disk_is_addressed() {
        assert!(disk_line(&disk(512, 512), "").ends_with("512 B sectors"));
        assert!(disk_line(&disk(512, 4096), "").ends_with("512 B sectors, 4096 B physical"));
        // when the system doesn't say what is stored there is nothing to add
        assert!(disk_line(&disk(512, 0), "").ends_with("512 B sectors"));
        let line = disk_line(&disk(4096, 4096), "  [has file systems mounted]");
        assert!(line.contains("4096 B sectors  [has file systems mounted]"), "{line}");
        assert!(line.starts_with("disk:sdb"), "{line}");
    }
}
