use crate::analysis::shared::model::{AnalysisResult, ButtonMap, InterfaceMap, OffsetMap, SchemaMap};
pub use buttons::buttons;
pub use interfaces::interfaces;
pub use offsets::offsets;
pub use schemas::schemas;

use std::any::type_name;
use std::collections::BTreeMap;

use anyhow::Result;

use log::{error, info};

use memflow::prelude::v1::*;

const PATTERN_CAPTURE_SLOTS: usize = 2;
const MAX_NAME_BYTES: usize = 128;
mod buttons;
mod interfaces;
mod offsets;
mod schemas;

pub fn analyze_all<P: Process + MemoryView>(process: &mut P) -> Result<AnalysisResult> {
	let buttons: ButtonMap = analyze(process, buttons);

	info!("found {} buttons", buttons.len());

	let interfaces: InterfaceMap = analyze(process, interfaces);

	info!(
		"found {} interfaces across {} modules",
		interfaces.values().map(BTreeMap::len).sum::<usize>(),
		interfaces.len()
	);

	let offsets: OffsetMap = analyze(process, offsets);

	info!(
		"found {} offsets across {} modules",
		offsets.values().map(BTreeMap::len).sum::<usize>(),
		offsets.len()
	);

	let schemas: SchemaMap = analyze(process, schemas);

	let (class_count, enum_count) = schemas
		.values()
		.fold((0, 0), |(classes, enums), (class_vec, enum_vec)| {
			(classes + class_vec.len(), enums + enum_vec.len())
		});

	info!(
		"found {} classes and {} enums across {} modules",
		class_count,
		enum_count,
		schemas.len()
	);

	let build_number: Option<u32> = offsets.get("engine2.dll").and_then(|values| {
		let offset: &u64 = values.get("dwBuildNumber")?;
		let module: ModuleInfo = process.module_by_name("engine2.dll").ok()?;
		process.read(module.base + *offset).data().ok()
	});

	Ok(AnalysisResult {
		client_module: "client.dll",
		build_number,
		buttons,
		interfaces,
		offsets,
		schemas,
	})
}

fn analyze<P, F, T>(process: &mut P, f: F) -> T
where
	P: Process + MemoryView,
	F: FnOnce(&mut P) -> Result<T>,
	T: Default,
{
	let name: &str = type_name::<F>();

	match f(process) {
		Ok(result) => result,
		Err(err) => {
			error!("failed to read {}: {}", name, err);

			T::default()
		}
	}
}
