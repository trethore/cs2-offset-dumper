pub use buttons::*;
pub use interfaces::*;
pub use offsets::*;
pub use schemas::*;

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

#[derive(Debug)]
pub struct AnalysisResult {
	pub buttons: ButtonMap,
	pub interfaces: InterfaceMap,
	pub offsets: OffsetMap,
	pub schemas: SchemaMap,
}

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

	Ok(AnalysisResult {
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
