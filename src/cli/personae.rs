//! `personae` — dramatis personae overlay.

use std::process::ExitCode;

use super::common::{emit_report, resolve_sector_with_cfg, ReportArgs};

pub(crate) fn run_personae(args: ReportArgs) -> Result<ExitCode, sectorforge::SectorError> {
    let ReportArgs {
        project,
        sector,
        out,
        json,
    } = args;
    let project = project.as_ref();
    let sector = sector.as_ref();
    let out = out.as_ref();

    let (sec, cfg) =
        resolve_sector_with_cfg(project, sector, |input| input.catalogs.personae.clone())?;
    let report = sectorforge::derive_personae_with(&sec, &cfg);
    emit_report(
        out,
        json,
        &report,
        |dir| {
            sectorforge::write_personae(dir, &report)?;
            println!("Wrote {dir}/personae.md and {dir}/personae.json");
            Ok(())
        },
        || sectorforge::personae::render_markdown(&report),
    )?;
    Ok(ExitCode::SUCCESS)
}
