use std::fmt::{self, Write};

pub(super) struct Formatter<'a> {
	out: &'a mut String,
	indent_size: usize,
	indent_level: usize,
}

impl<'a> Formatter<'a> {
	pub(super) fn new(out: &'a mut String, indent_size: usize) -> Self {
		Self {
			out,
			indent_size,
			indent_level: 0,
		}
	}

	pub(super) fn block<F>(&mut self, heading: &str, semicolon: bool, f: F) -> fmt::Result
	where
		F: FnOnce(&mut Self) -> fmt::Result,
	{
		writeln!(self, "{} {{", heading)?;

		self.indent(f)?;

		writeln!(self, "{}", if semicolon { "};" } else { "}" })?;

		Ok(())
	}

	pub(super) fn indent<F>(&mut self, f: F) -> fmt::Result
	where
		F: FnOnce(&mut Self) -> fmt::Result,
	{
		self.indent_level += 1;

		f(self)?;

		self.indent_level -= 1;

		Ok(())
	}

	#[inline]
	fn push_indentation(&mut self) {
		if self.indent_level > 0 {
			let indentation: String = " ".repeat(self.indent_level * self.indent_size);

			self.out.push_str(&indentation);
		}
	}
}

impl<'a> Write for Formatter<'a> {
	fn write_str(&mut self, s: &str) -> fmt::Result {
		for line in s.split_inclusive('\n') {
			self.write_line(line);
		}
		Ok(())
	}
}
impl Formatter<'_> {
	fn write_line(&mut self, line: &str) {
		let starts_line: bool = self.out.ends_with('\n') && line != "\n";
		if starts_line {
			self.push_indentation();
		}
		self.out.push_str(line);
	}
}
