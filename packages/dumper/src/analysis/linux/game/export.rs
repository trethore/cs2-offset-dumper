use super::{CLIENT, Finding, GameDump, GameOffsets, ModuleReport, Registrations, Scope, Scopes};
use crate::analysis::{AnalysisResult, ButtonMap, Class, ClassMetadata, Enum, InterfaceMap, OffsetMap, SchemaMap};
use anyhow::Result;
use std::collections::BTreeMap;

impl GameDump {
	pub fn into_analysis(self, report: &ModuleReport) -> Result<AnalysisResult> {
		let buttons: ButtonMap = match self.buttons {
			Finding::Found(map) => map,
			Finding::Unavailable(_) => Default::default(),
		};
		Ok(AnalysisResult {
			client_module: CLIENT,
			build_number: self.build_number,
			buttons,
			interfaces: resolved_interfaces(report),
			offsets: found_offsets(self.offsets),
			schemas: found_schemas(self.schemas)?,
		})
	}
}

fn resolved_interfaces(report: &ModuleReport) -> InterfaceMap {
	let mut interfaces: InterfaceMap = InterfaceMap::new();
	for module in &report.modules {
		let Some(Registrations::Read { entries }) = &module.registrations else {
			continue;
		};
		let values: BTreeMap<String, u64> = entries
			.iter()
			.filter_map(|entry| entry.instance_rva.map(|rva| (entry.name.clone(), rva)))
			.collect();
		if !values.is_empty() {
			interfaces.insert(module.name.clone(), values);
		}
	}
	interfaces
}

fn found_offsets(findings: GameOffsets) -> OffsetMap {
	let mut offsets: OffsetMap = OffsetMap::new();
	for (module, values) in findings {
		let found: BTreeMap<String, u64> = values
			.into_iter()
			.filter_map(|(name, finding)| match finding {
				Finding::Found(value) => Some((name.to_owned(), value)),
				Finding::Unavailable(_) => None,
			})
			.collect();
		if !found.is_empty() {
			offsets.insert(module.to_owned(), found);
		}
	}
	offsets
}

fn found_schemas(findings: Finding<Scopes>) -> Result<SchemaMap> {
	let mut schemas: SchemaMap = SchemaMap::new();
	let Finding::Found(scopes) = findings else {
		return Ok(schemas);
	};
	for (module, scope) in scopes {
		if let Finding::Found(scope) = scope {
			schemas.insert(module, scope.into_types()?);
		}
	}
	Ok(schemas)
}

impl Scope {
	fn into_types(self) -> Result<(Vec<Class>, Vec<Enum>)> {
		let classes: Vec<Class> = self
			.classes
			.into_iter()
			.map(|(name, class)| Class {
				name,
				module_name: class.module,
				parent_name: class.parent,
				fields: class.fields,
				metadata: class
					.metadata
					.into_iter()
					.map(|name| ClassMetadata::Unknown { name })
					.collect(),
			})
			.collect();
		let mut enums: Vec<Enum> = Vec::new();
		for (name, entry) in self.enums {
			enums.push(Enum {
				name,
				alignment: entry.width,
				size: entry.members.len().try_into()?,
				members: entry.members,
			});
		}
		Ok((classes, enums))
	}
}
