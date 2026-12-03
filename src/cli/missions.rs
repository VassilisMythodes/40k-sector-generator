//! `missions` — deterministic mission / quest seeds.

use std::process::ExitCode;

use super::common::{emit_report, resolve_sector_with_cfg, ReportArgs};

#[derive(Debug, clap::Args)]
pub(super) struct MissionsArgs {
    #[command(flatten)]
    pub report: ReportArgs,
    #[arg(long)]
    pub player: bool,
}

pub(crate) fn run_missions(args: MissionsArgs) -> Result<ExitCode, sectorforge::SectorError> {
    let MissionsArgs { report, player } = args;
    let ReportArgs {
        project,
        sector,
        out,
        json,
    } = report;
    let project = project.as_ref();
    let sector = sector.as_ref();
    let out = out.as_ref();

    let (sec, mut cfg) =
        resolve_sector_with_cfg(project, sector, |input| input.catalogs.missions.clone())?;
    cfg.player_edition = player;
    let report = sectorforge::derive_missions_with(&sec, &cfg);
    emit_report(
        out,
        json,
        &report,
        |dir| {
            sectorforge::write_missions(dir, &report, &cfg)?;
            println!("Wrote {dir}/missions.md and {dir}/missions.json");
            Ok(())
        },
        || sectorforge::missions::render_markdown(&report, &cfg),
    )?;
    Ok(ExitCode::SUCCESS)
}
