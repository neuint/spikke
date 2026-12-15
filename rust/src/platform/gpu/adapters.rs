//! The adapters of this machine: the one a name picks, and the list `spikke info` prints.

use wgpu::{Adapter, AdapterInfo, Features, Instance, InstanceDescriptor, Limits};

use crate::platform::error::Result;

/// Every adapter `instance` can use, in the order [`print_adapters`] numbers
/// them. Adapter selection uses the same list, so every listed adapter can be
/// picked by name.
pub(super) fn adapters(instance: &Instance) -> Vec<Adapter> {
    pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()))
}

/// Picks the adapter for `--adapter NAME`. `adapters` holds each adapter's
/// name and its [`describe_adapter`] line. An adapter whose name equals `name`
/// wins; otherwise exactly one line must contain `name`. Both comparisons
/// ignore case. Refuses with the candidate lines rather than guessing.
pub(super) fn match_adapter(name: &str, adapters: &[(String, String)]) -> Result<usize> {
    if adapters.is_empty() {
        return Err("no WebGPU adapter found".into());
    }
    let wanted = name.to_lowercase();
    let exact: Vec<usize> = (0..adapters.len())
        .filter(|&i| adapters[i].0.to_lowercase() == wanted)
        .collect();
    if let [index] = exact.as_slice() {
        return Ok(*index);
    }
    let matches: Vec<usize> = (0..adapters.len())
        .filter(|&i| adapters[i].1.to_lowercase().contains(&wanted))
        .collect();
    let list = |indices: &[usize]| -> String {
        let mut text = String::new();
        for &i in indices {
            text.push_str("\n  ");
            text.push_str(&adapters[i].1);
        }
        text
    };
    match matches.as_slice() {
        [index] => Ok(*index),
        [] => {
            let all: Vec<usize> = (0..adapters.len()).collect();
            Err(format!(
                "no adapter matches \"{name}\"; the adapters are:{}",
                list(&all)
            )
            .into())
        }
        several => Err(format!(
            "\"{name}\" matches {} adapters; give more of the name:{}",
            several.len(),
            list(several)
        )
        .into()),
    }
}

/// Prints every adapter wgpu can see; handy for checking the driver setup.
pub fn print_adapters() -> Result<()> {
    let instance = Instance::new(InstanceDescriptor::new_without_display_handle_from_env());
    let adapters = adapters(&instance);
    if adapters.is_empty() {
        return Err("no WebGPU adapter found".into());
    }
    let defaults = Limits::default();
    for (i, adapter) in adapters.iter().enumerate() {
        let limits = adapter.limits();
        println!("Adapter {i}: {}", describe_adapter(&adapter.get_info()));
        println!(
            "  timestamp queries: {}",
            adapter.features().contains(Features::TIMESTAMP_QUERY)
        );
        println!(
            "  {:<40} {:>14} {:>14}",
            "limit", "this adapter", "WebGPU default"
        );
        #[rustfmt::skip]
        let rows: [(&str, u64, u64, Unit); 10] = [
            ("max_buffer_size", limits.max_buffer_size, defaults.max_buffer_size, Unit::Bytes),
            ("max_storage_buffer_binding_size", limits.max_storage_buffer_binding_size, defaults.max_storage_buffer_binding_size, Unit::Bytes),
            ("max_uniform_buffer_binding_size", limits.max_uniform_buffer_binding_size, defaults.max_uniform_buffer_binding_size, Unit::Bytes),
            ("max_storage_buffers_per_shader_stage", limits.max_storage_buffers_per_shader_stage.into(), defaults.max_storage_buffers_per_shader_stage.into(), Unit::Count),
            ("max_compute_workgroup_storage_size", limits.max_compute_workgroup_storage_size.into(), defaults.max_compute_workgroup_storage_size.into(), Unit::Bytes),
            ("max_compute_invocations_per_workgroup", limits.max_compute_invocations_per_workgroup.into(), defaults.max_compute_invocations_per_workgroup.into(), Unit::Count),
            ("max_compute_workgroup_size_x", limits.max_compute_workgroup_size_x.into(), defaults.max_compute_workgroup_size_x.into(), Unit::Count),
            ("max_compute_workgroups_per_dimension", limits.max_compute_workgroups_per_dimension.into(), defaults.max_compute_workgroups_per_dimension.into(), Unit::Count),
            ("min_storage_buffer_offset_alignment", limits.min_storage_buffer_offset_alignment.into(), defaults.min_storage_buffer_offset_alignment.into(), Unit::Bytes),
            ("max_bind_groups", limits.max_bind_groups.into(), defaults.max_bind_groups.into(), Unit::Count),
        ];
        for (name, value, default, unit) in rows {
            println!(
                "  {name:<40} {:>14} {:>14}",
                unit.format(value),
                unit.format(default)
            );
        }
    }
    Ok(())
}

/// How `print_adapters` shows a limit's value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Bytes,
    Count,
}

impl Unit {
    fn format(self, value: u64) -> String {
        const KIB: u64 = 1024;
        const MIB: u64 = 1024 * KIB;
        const GIB: u64 = 1024 * MIB;
        match self {
            Unit::Count => value.to_string(),
            Unit::Bytes if value >= GIB => format!("{:.2} GiB", value as f64 / GIB as f64),
            Unit::Bytes if value >= MIB => format!("{:.0} MiB", value as f64 / MIB as f64),
            Unit::Bytes if value >= KIB => format!("{:.0} KiB", value as f64 / KIB as f64),
            Unit::Bytes => format!("{value} B"),
        }
    }
}

pub(super) fn describe_adapter(info: &AdapterInfo) -> String {
    let driver = format!("{} {}", info.driver, info.driver_info);
    let driver = driver.trim();
    if driver.is_empty() {
        // Metal reports no driver strings.
        format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type)
    } else {
        format!(
            "{} ({:?}, {:?}, driver: {driver})",
            info.name, info.backend, info.device_type
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter_list() -> Vec<(String, String)> {
        [
            (
                "AMD Radeon Pro 555X",
                "AMD Radeon Pro 555X (Metal, DiscreteGpu)",
            ),
            (
                "Intel(R) UHD Graphics 630",
                "Intel(R) UHD Graphics 630 (Metal, IntegratedGpu)",
            ),
        ]
        .map(|(name, line)| (name.to_string(), line.to_string()))
        .to_vec()
    }

    #[test]
    fn matches_part_of_name() {
        assert_eq!(match_adapter("intel", &adapter_list()).unwrap(), 1);
    }

    #[test]
    fn matches_case_insensitively() {
        assert_eq!(match_adapter("rAdEoN", &adapter_list()).unwrap(), 0);
    }

    #[test]
    fn matches_backend_and_type_text() {
        assert_eq!(match_adapter("integrated", &adapter_list()).unwrap(), 1);
    }

    #[test]
    fn no_match_lists_adapters() {
        let err = match_adapter("nvidia", &adapter_list())
            .unwrap_err()
            .to_string();
        assert!(
            err.starts_with("no adapter matches \"nvidia\"; the adapters are:"),
            "{err}"
        );
        assert!(
            err.contains("\n  AMD Radeon Pro 555X (Metal, DiscreteGpu)"),
            "{err}"
        );
        assert!(
            err.contains("\n  Intel(R) UHD Graphics 630 (Metal, IntegratedGpu)"),
            "{err}"
        );
    }

    #[test]
    fn several_matches_refused() {
        let err = match_adapter("metal", &adapter_list())
            .unwrap_err()
            .to_string();
        assert!(
            err.starts_with("\"metal\" matches 2 adapters; give more of the name:"),
            "{err}"
        );
        assert!(
            err.contains("\n  AMD Radeon Pro 555X (Metal, DiscreteGpu)"),
            "{err}"
        );
    }

    #[test]
    fn ambiguous_identical_lines() {
        let twins = vec![adapter_list()[0].clone(), adapter_list()[0].clone()];
        let err = match_adapter("amd", &twins).unwrap_err().to_string();
        assert!(err.contains("matches 2 adapters"), "{err}");
    }

    #[test]
    fn exact_name_wins_over_substring() {
        let list = vec![
            ("GPU".to_string(), "GPU (Vulkan, Cpu)".to_string()),
            (
                "GPU Pro".to_string(),
                "GPU Pro (Vulkan, DiscreteGpu)".to_string(),
            ),
        ];
        assert_eq!(match_adapter("gpu", &list).unwrap(), 0);
    }

    #[test]
    fn no_adapters() {
        let err = match_adapter("x", &[]).unwrap_err().to_string();
        assert_eq!(err, "no WebGPU adapter found");
    }
}
