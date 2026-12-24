//! Is there a root of ours on the one partition of this name? Only reads. The verdict tells "no root of ours" apart
//! from "could not read" and from "ours, and written to", and every answer is one line of a declared shape
//! (schema/report.schema.json).

mod counters;
mod ext4;
mod node;
mod partition;
mod verdict;

pub use counters::{written, Sectors};
pub use node::{BlockNodes, Node, Nodes};
pub use verdict::{look, Finding, Reason, Report, Verdict, Wanted};
