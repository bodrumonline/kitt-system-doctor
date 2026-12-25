//! Measurement collectors. No UI and no actions: nothing here changes the
//! system, and every quantity that can be missing is a [`reading::Reading`].

pub mod attribution;
pub mod automation;
pub mod battery;
pub mod cgroup;
mod cgroup_index;
pub mod cpu;
pub mod cpu_info;
pub mod cpu_temp;
pub mod disks;
pub mod display;
pub mod dns;
mod drm_clients;
pub mod gpu;
pub mod gpu_attribution;
pub mod gpu_users;
pub mod health;
pub mod input;
pub mod interfaces;
pub mod journal;
pub mod latency;
pub mod lineage;
pub mod links;
pub mod memory;
mod netlink;
pub mod network;
pub mod pcie;
pub mod pressure;
pub mod processes;
pub mod reading;
pub mod records;
pub mod route;
pub mod run;
pub mod sampler;
pub mod schedule;
pub mod sensors;
pub mod service_detail;
pub mod services;
pub mod sleep;
pub mod startup;
pub mod system;
pub mod udp;
pub mod units;
pub mod usb;
pub mod wifi;

pub use sampler::{Sampler, Snapshot};
