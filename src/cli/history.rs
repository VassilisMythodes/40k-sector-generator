//! `history` — derive chronicle of in-universe events.

use std::process::ExitCode;

use super::common::{emit_report, resolve_sector_with_cfg, ReportArgs};

pub(crate) fn run_history(args: ReportArgs) -> Result<ExitCode, sectorforge::SectorError> {
    let ReportArgs {
        project,
        sector,
        out,
        json,
    } = args;
    let project = project.as_ref();
    let sector = sector.as_ref();
    let out = out.as_ref();

    let (sec, mut cfg) =
        resolve_sector_with_cfg(project, sector, |input| input.catalogs.history.clone())?;
    cfg.enabled = true;
    let report = sectorforge::derive_history_with(&sec, &cfg);
    emit_report(
        out,
        json,
        &report,
        |dir| {
            sectorforge::write_history(dir, &report, &cfg)?;
            println!("Wrote {dir}/history.md and {dir}/history.json");
            Ok(())
        },
        || sectorforge::history::render_markdown(&report, &cfg),
    )?;
    Ok(ExitCode::SUCCESS)
}
