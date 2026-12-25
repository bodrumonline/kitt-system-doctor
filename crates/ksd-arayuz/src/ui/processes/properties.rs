use std::path::PathBuf;

use crate::monitor;

/// Heavy lookups behind the Properties modal — each walks `/proc`. Computed when
/// the modal opens, then re-used until the user clicks Reload or opens another
/// PID. The app turns this into the modal's stat / path rows.
pub struct ProcessPropertiesView {
    pub id: monitor::processes::ProcId,
    pub cwd: Option<String>,
    pub fd_count: Option<usize>,
    pub configs: Vec<PathBuf>,
    /// The systemd unit it runs in, and whether that is the user's own.
    pub unit: Option<(String, bool)>,
}

pub fn build_properties_view(p: &monitor::processes::ProcInfo) -> ProcessPropertiesView {
    ProcessPropertiesView {
        id: p.id(),
        cwd: monitor::processes::read_cwd(p.pid),
        fd_count: monitor::processes::read_fd_count(p.pid),
        unit: monitor::lineage::unit_of(p.pid),
        configs: monitor::processes::find_config_paths(&p.name, &p.exe),
    }
}
