//! Completeness rules for Planning Document Format v2.
//!
//! A v2 document may hold only what the domain model records. Every write
//! renders the document from the model, so anything the model has no slot for
//! would be dropped without notice. These rules reject such content when the
//! document is validated, before any write can drop it: unknown frontmatter and
//! task-graph keys, YAML comment lines, headings and text outside the sections
//! the format defines, and hand edits to the generated Task Details view.
//!
//! v1 documents are not checked here; v1 keeps its original tolerance.

use std::collections::BTreeSet;

use crate::diagnostic::{Diagnostic, DiagnosticCode};
use crate::markdown::{
    Heading, frontmatter_bounds, parse_headings, section_end, task_details_markdown,
    task_graph_marker_range, task_graph_yaml,
};
use crate::model::{OperatorPlan, TaskId};
use crate::yaml::{self, Value};

const FRONTMATTER_KEYS: [&str; 14] = [
    "plan_format_version",
    "plan_id",
    "title",
    "status",
    "created_at",
    "updated_at",
    "owner",
    "source",
    "bug",
    "execution",
    "project",
    "agent_generated",
    "agent_model",
    "agent_date",
];
const AGENT_KEYS: [&str; 3] = ["agent_generated", "agent_model", "agent_date"];
const SOURCE_KEYS: [&str; 4] = ["type", "url", "external_id", "imported_at"];
const BUG_KEYS: [&str; 4] = ["summary", "severity", "affected_area", "user_impact"];
const EXECUTION_KEYS: [&str; 3] = [
    "requires_operator_approval_before_implementation",
    "requires_plan_updates_during_execution",
    "task_graph_status",
];
const PROJECT_KEYS: [&str; 2] = ["slug", "remote"];
const TASK_KEYS: [&str; 11] = [
    "id",
    "title",
    "status",
    "owner",
    "depends_on",
    "description",
    "work_items",
    "invariants",
    "acceptance_checks",
    "hidden_criteria",
    "completion_evidence",
];
const HIDDEN_KEYS: [&str; 11] = [
    "claim",
    "criticality",
    "evaluator",
    "check",
    "ask",
    "why_hidden",
    "counterfactual",
    "verdict",
    "rationale",
    "evidence_needed",
    "evidence",
];
const EVIDENCE_KEYS: [&str; 2] = ["summary", "provenance"];

const ADR_SECTIONS: [&str; 8] = [
    "problem statement",
    "source material",
    "context",
    "constraints",
    "non-goals",
    "decision",
    "alternatives considered",
    "consequences",
];
const LOG_SECTIONS: [&str; 2] = ["operator guidance log", "decision log"];
const DETAIL_SUBSECTIONS: [&str; 5] = [
    "description",
    "work items",
    "invariants",
    "acceptance checks",
    "completion evidence",
];

/// Diagnostics for every v2 completeness rule `source` breaks.
pub fn completeness_diagnostics(source: &str, plan: &OperatorPlan) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    if let Some((start, end, body_start)) = frontmatter_bounds(source) {
        let frontmatter = source.get(start..end).unwrap_or_default();
        if let Ok(value) = yaml::from_str::<Value>(frontmatter) {
            frontmatter_keys(&value, &mut diagnostics);
        }
        comment_lines(frontmatter, "frontmatter", &mut diagnostics);
        let body = source.get(body_start..).unwrap_or_default();
        let graph = task_graph_marker_range(source).map(|(begin, finish)| {
            (
                begin.saturating_sub(body_start),
                finish.saturating_sub(body_start),
            )
        });
        Structure::new(body, graph, plan, &mut diagnostics).check();
    }
    if let Some((graph, _)) = task_graph_yaml(source) {
        if let Ok(value) = yaml::from_str::<Value>(graph) {
            graph_keys(&value, &mut diagnostics);
        }
        comment_lines(graph, "task graph", &mut diagnostics);
    }
    diagnostics
}

fn unknown_field(diagnostics: &mut Vec<Diagnostic>, message: String) {
    diagnostics.push(Diagnostic::new(DiagnosticCode::UnknownField, message, None));
}

fn structure(diagnostics: &mut Vec<Diagnostic>, message: String) {
    diagnostics.push(Diagnostic::new(
        DiagnosticCode::InvalidDocumentStructure,
        message,
        None,
    ));
}

/// Report every key of `value` not in `allowed`, naming `place`. A value that
/// is not a mapping has no keys to report; its shape is the parser's concern.
fn unknown_keys(value: &Value, allowed: &[&str], place: &str, diagnostics: &mut Vec<Diagnostic>) {
    for name in mapping_keys(value) {
        if !allowed.contains(&name.as_str()) {
            unknown_field(
                diagnostics,
                format!(
                    "{place} declares '{name}', which Planning Document Format v2 does not \
define; a rewrite would drop it"
                ),
            );
        }
    }
}

fn mapping_keys(value: &Value) -> Vec<String> {
    match value {
        Value::Mapping(entries) => entries
            .iter()
            .map(|(key, _)| key.clone().into_text())
            .collect(),
        _ => Vec::new(),
    }
}

fn entry<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Mapping(entries) => entries
            .iter()
            .find(|(name, _)| matches!(name, Value::String(name) if name == key))
            .map(|(_, value)| value),
        _ => None,
    }
}

fn items(value: Option<&Value>) -> &[Value] {
    match value {
        Some(Value::Sequence(values)) => values,
        _ => &[],
    }
}

fn frontmatter_keys(value: &Value, diagnostics: &mut Vec<Diagnostic>) {
    unknown_keys(value, &FRONTMATTER_KEYS, "frontmatter", diagnostics);
    for (key, allowed) in [
        ("source", SOURCE_KEYS.as_slice()),
        ("bug", BUG_KEYS.as_slice()),
        ("execution", EXECUTION_KEYS.as_slice()),
        ("project", PROJECT_KEYS.as_slice()),
    ] {
        if let Some(nested) = entry(value, key) {
            unknown_keys(nested, allowed, &format!("frontmatter {key}"), diagnostics);
        }
    }
    let present = AGENT_KEYS
        .iter()
        .filter(|key| entry(value, key).is_some())
        .count();
    if present != 0 && present != AGENT_KEYS.len() {
        diagnostics.push(Diagnostic::new(
            DiagnosticCode::RequiredValue,
            "frontmatter agent_generated, agent_model and agent_date travel together: \
declare all three or none",
            None,
        ));
    }
}

fn graph_keys(value: &Value, diagnostics: &mut Vec<Diagnostic>) {
    unknown_keys(value, &["tasks"], "task graph", diagnostics);
    for task in items(entry(value, "tasks")) {
        let id = entry(task, "id").map_or_else(String::new, |id| id.clone().into_text());
        let place = format!("task {id}");
        unknown_keys(task, &TASK_KEYS, &place, diagnostics);
        for (index, criterion) in items(entry(task, "hidden_criteria")).iter().enumerate() {
            let place = format!("task {id} hidden_criteria[{index}]");
            unknown_keys(criterion, &HIDDEN_KEYS, &place, diagnostics);
            for (record_index, record) in items(entry(criterion, "evidence")).iter().enumerate() {
                let place = format!("{place} evidence[{record_index}]");
                unknown_keys(record, &EVIDENCE_KEYS, &place, diagnostics);
            }
        }
    }
}

/// Report full-line YAML comments, which no rewrite preserves. Lines inside a
/// block scalar (`|` or `>`) are content, not comments, and are skipped. A
/// trailing comment after a value is not detected.
fn comment_lines(yaml_text: &str, place: &str, diagnostics: &mut Vec<Diagnostic>) {
    let mut scalar_indent: Option<usize> = None;
    for (index, line) in yaml_text.lines().enumerate() {
        let content = line.trim_start();
        let indent = line.len().saturating_sub(content.len());
        if scalar_indent.is_some_and(|open| content.is_empty() || indent > open) {
            continue;
        }
        scalar_indent = None;
        if content.starts_with('#') {
            structure(
                diagnostics,
                format!(
                    "{place} line {} is a YAML comment, which a rewrite would drop",
                    index.saturating_add(1)
                ),
            );
        } else if opens_block_scalar(content) {
            scalar_indent = Some(indent);
        }
    }
}

fn opens_block_scalar(content: &str) -> bool {
    let token = content.trim_end().rsplit(' ').next().unwrap_or_default();
    let mut characters = token.chars();
    matches!(characters.next(), Some('|' | '>'))
        && characters.all(|character| matches!(character, '-' | '+' | '0'..='9'))
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum Top {
    Adr,
    Graph,
    Details,
    Protocol,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum Second {
    /// Free prose whose subheadings are part of the text.
    Prose,
    /// Source Material, whose first two subsections are fixed.
    SourceMaterial,
    /// One task's generated Task Details view.
    Task,
}

/// One pass over the body's headings, tracking the enclosing `#` and `##`.
struct Structure<'a, 'd> {
    body: &'a str,
    headings: Vec<Heading>,
    graph: Option<(usize, usize)>,
    plan: &'a OperatorPlan,
    diagnostics: &'d mut Vec<Diagnostic>,
    seen: BTreeSet<String>,
    top: Option<Top>,
    second: Option<Second>,
    task: Option<TaskId>,
    material_subsections: usize,
}

impl<'a, 'd> Structure<'a, 'd> {
    fn new(
        body: &'a str,
        graph: Option<(usize, usize)>,
        plan: &'a OperatorPlan,
        diagnostics: &'d mut Vec<Diagnostic>,
    ) -> Self {
        Self {
            body,
            headings: parse_headings(body),
            graph,
            plan,
            diagnostics,
            seen: BTreeSet::new(),
            top: None,
            second: None,
            task: None,
            material_subsections: 0,
        }
    }

    fn check(mut self) {
        let first = self
            .headings
            .first()
            .map_or(self.body.len(), |heading| heading.section_start);
        if !self.text(0, first).trim().is_empty() {
            structure(
                self.diagnostics,
                "text before the '# ADR:' heading is not part of any section".to_owned(),
            );
        }
        for (index, heading) in self.headings.clone().into_iter().enumerate() {
            self.visit(index, &heading);
        }
    }

    fn text(&self, start: usize, end: usize) -> &'a str {
        self.body.get(start..end.max(start)).unwrap_or_default()
    }

    /// Text between a heading and the next heading of any level.
    fn own_text(&self, index: usize, heading: &Heading) -> &'a str {
        let next = self
            .headings
            .get(index.saturating_add(1))
            .map_or(self.body.len(), |next| next.section_start);
        self.text(heading.content_start, next)
    }

    fn once(&mut self, key: String, heading: &Heading) {
        if !self.seen.insert(key) {
            structure(
                self.diagnostics,
                format!("heading '{}' appears more than once", heading.text),
            );
        }
    }

    fn visit(&mut self, index: usize, heading: &Heading) {
        match heading.level {
            1 => self.visit_top(index, heading),
            2 => self.visit_second(index, heading),
            _ => self.visit_nested(heading),
        }
    }

    fn visit_top(&mut self, index: usize, heading: &Heading) {
        self.second = None;
        let name = heading.text.to_lowercase();
        self.top = if name.starts_with("adr:") {
            Some(Top::Adr)
        } else {
            match name.as_str() {
                "task graph" => Some(Top::Graph),
                "task details" => Some(Top::Details),
                "execution protocol" => Some(Top::Protocol),
                _ => None,
            }
        };
        let Some(top) = self.top else {
            structure(
                self.diagnostics,
                format!(
                    "heading '# {}' is not a section Planning Document Format v2 defines",
                    heading.text
                ),
            );
            return;
        };
        self.once(format!("{top:?}"), heading);
        let own = self.own_text(index, heading);
        let stray = match top {
            Top::Adr | Top::Details => !own.trim().is_empty(),
            Top::Graph => self.graph_has_stray_text(heading.content_start, own),
            Top::Protocol => false,
        };
        if stray {
            structure(
                self.diagnostics,
                format!(
                    "text directly under '# {}' is not part of any section",
                    heading.text
                ),
            );
        }
    }

    /// Whether `own`, the text under `# Task Graph` starting at `start`, holds
    /// anything besides the marked task-graph block.
    fn graph_has_stray_text(&self, start: usize, own: &str) -> bool {
        let end = start.saturating_add(own.len());
        let (before, after) = match self.graph {
            Some((begin, finish)) if begin >= start && finish <= end => {
                (self.text(start, begin), self.text(finish, end))
            }
            _ => (own, ""),
        };
        !(before.trim().is_empty() && after.trim().is_empty())
    }

    fn visit_second(&mut self, index: usize, heading: &Heading) {
        let name = heading.text.to_lowercase();
        self.second = match self.top {
            Some(Top::Protocol) => {
                structure(
                    self.diagnostics,
                    format!(
                        "'## {}' must not appear inside '# Execution Protocol'",
                        heading.text
                    ),
                );
                Some(Second::Prose)
            }
            top => self.classify_second(top, &name, heading),
        };
        let own = self.own_text(index, heading);
        let stray = match self.second {
            Some(Second::SourceMaterial) => !own.trim().is_empty(),
            Some(Second::Task) => own.lines().any(|line| {
                !(line.trim().is_empty()
                    || line.starts_with("Status: ")
                    || line.starts_with("Depends on: "))
            }),
            Some(Second::Prose) | None => false,
        };
        if stray {
            self.detail_or_structure(format!(
                "text directly under '## {}' is not part of any section",
                heading.text
            ));
        }
        if self.second == Some(Second::Task) {
            self.compare_details(index, heading);
        }
    }

    fn classify_second(
        &mut self,
        top: Option<Top>,
        name: &str,
        heading: &Heading,
    ) -> Option<Second> {
        let named = if LOG_SECTIONS.contains(&name) && top.is_some() {
            Some(Second::Prose)
        } else if top == Some(Top::Adr) && ADR_SECTIONS.contains(&name) {
            Some(if name == "source material" {
                Second::SourceMaterial
            } else {
                Second::Prose
            })
        } else {
            None
        };
        if let Some(second) = named {
            self.once(name.to_owned(), heading);
            if second == Second::SourceMaterial {
                self.material_subsections = 0;
            }
            return Some(second);
        }
        if top == Some(Top::Details)
            && let Some(id) = self.task_id(heading)
        {
            self.once(format!("task {id}"), heading);
            self.task = Some(id);
            return Some(Second::Task);
        }
        let message = if top == Some(Top::Details) {
            format!(
                "'## {}' in Task Details names no task in the graph",
                heading.text
            )
        } else {
            format!(
                "heading '## {}' is not a section Planning Document Format v2 defines here",
                heading.text
            )
        };
        self.detail_or_structure(message);
        None
    }

    fn task_id(&self, heading: &Heading) -> Option<TaskId> {
        let candidate = heading.text.split_whitespace().next()?;
        let id = TaskId::parse(candidate).ok()?;
        self.plan
            .tasks
            .iter()
            .any(|task| task.id == id)
            .then_some(id)
    }

    fn visit_nested(&mut self, heading: &Heading) {
        let name = heading.text.to_lowercase();
        let third = heading.level == 3;
        let problem = match (self.top, self.second) {
            (_, Some(Second::SourceMaterial)) if third => self.material_problem(&name),
            (_, Some(Second::Task)) if third && !DETAIL_SUBSECTIONS.contains(&name.as_str()) => {
                Some("Task Details holds no such subsection; a rewrite would drop it")
            }
            (Some(Top::Protocol), None) | (_, Some(_)) => None,
            (_, None) => Some("heading is outside any section the format defines"),
        };
        if let Some(problem) = problem {
            let message = format!("'{}': {problem}", heading.text);
            self.detail_or_structure(message);
        }
    }

    /// Count a `###` under Source Material and check the first two are
    /// Ticket and then Discussion Summary.
    fn material_problem(&mut self, name: &str) -> Option<&'static str> {
        self.material_subsections = self.material_subsections.saturating_add(1);
        let expected = match self.material_subsections {
            1 => "ticket",
            2 => "discussion summary",
            _ => return None,
        };
        (name != expected).then_some(
            "Source Material must open with '### Ticket' and then '### Discussion Summary'",
        )
    }

    /// Task Details problems are detail mismatches; the rest are structural.
    fn detail_or_structure(&mut self, message: String) {
        let code = if self.top == Some(Top::Details) {
            DiagnosticCode::TaskDetailMismatch
        } else {
            DiagnosticCode::InvalidDocumentStructure
        };
        self.diagnostics.push(Diagnostic::new(code, message, None));
    }

    fn compare_details(&mut self, index: usize, heading: &Heading) {
        let end = section_end(&self.headings, index, self.body.len());
        let written = self.text(heading.section_start, end).trim();
        let plan = self.plan;
        let current = self.task.clone();
        for task in plan
            .tasks
            .iter()
            .filter(|task| Some(&task.id) == current.as_ref())
        {
            if written == task_details_markdown(task).trim() {
                continue;
            }
            self.diagnostics.push(Diagnostic::new(
                DiagnosticCode::StaleTaskDetails,
                format!(
                    "Task Details for {} differs from its task graph entry; run `planner fmt` \
to regenerate it",
                    task.id
                ),
                None,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse_markdown;

    const BASELINE: &str =
        include_str!("../tests/fixtures/format/2026-09-10-format-v2-baseline.md");
    const GRAPH: &str = "tasks:\n  - id: T001\n    hidden_criteria:\n      - claim: c\n        evidence:\n          - summary: s\n            provenance: p\n            weight: 2\n";

    fn messages(source: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
        let plan = parse_markdown(source)?;
        Ok(completeness_diagnostics(source, &plan)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect())
    }

    #[test]
    fn the_baseline_is_complete() -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(messages(BASELINE)?, [] as [std::string::String; 0]);
        Ok(())
    }

    #[test]
    fn malformed_yaml_is_left_to_the_syntax_validator() -> Result<(), Box<dyn std::error::Error>> {
        let plan = parse_markdown(BASELINE)?;
        let source = BASELINE.replacen("plan_format_version: 2", "plan_format_version: [", 1);
        assert_eq!(completeness_diagnostics(&source, &plan), []);
        let source = BASELINE.replacen("tasks:", "tasks: [", 1);
        assert_eq!(completeness_diagnostics(&source, &plan), []);
        Ok(())
    }

    #[test]
    fn an_unknown_protocol_subsection_is_reported() -> Result<(), Box<dyn std::error::Error>> {
        let source = format!("{BASELINE}\n## Unrecognized subsection\n\nextra text\n");
        assert_eq!(
            messages(&source)?,
            ["'## Unrecognized subsection' must not appear inside '# Execution Protocol'"]
        );
        Ok(())
    }

    #[test]
    fn a_source_without_regions_has_nothing_to_check() -> Result<(), Box<dyn std::error::Error>> {
        let plan = parse_markdown(BASELINE)?;
        assert_eq!(
            completeness_diagnostics("", &plan),
            [] as [crate::diagnostic::Diagnostic; 0]
        );
        Ok(())
    }

    #[test]
    fn non_mapping_values_have_no_keys() {
        let mut diagnostics = Vec::new();
        unknown_keys(&Value::Null, &[], "nothing", &mut diagnostics);
        assert_eq!(diagnostics, [] as [crate::diagnostic::Diagnostic; 0]);
        assert!(entry(&Value::Null, "id").is_none());
    }

    #[test]
    fn unknown_evidence_record_keys_are_reported() -> Result<(), Box<dyn std::error::Error>> {
        let graph: Value = yaml::from_str(GRAPH)?;
        let mut diagnostics = Vec::new();
        graph_keys(&graph, &mut diagnostics);
        let reported: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(reported.len(), 1);
        assert!(reported.iter().all(|message| {
            message.starts_with("task T001 hidden_criteria[0] evidence[0] declares 'weight'")
        }));
        Ok(())
    }

    #[test]
    fn block_scalar_lines_are_content_not_comments() {
        let mut diagnostics = Vec::new();
        comment_lines(
            "description: |\n  # not a comment\n\n  still content\n# a comment\nnotes: >-\n  # folded content\n",
            "task graph",
            &mut diagnostics,
        );
        assert_eq!(diagnostics.len(), 1);
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| diagnostic.message.starts_with("task graph line 5 "))
        );
    }

    /// Each case is one edit to the baseline and the message it must produce.
    /// Every rule is exercised here as well as through the CLI, so this test
    /// binary alone covers the module.
    const STRAY: [(&str, &str, &str); 18] = [
        (
            "status: approved\n",
            "status: approved\nextra_note: x\n",
            "frontmatter declares 'extra_note', which Planning Document Format v2 does not define; a rewrite would drop it",
        ),
        (
            "  severity: low\n",
            "  severity: low\n  priority: p2\n",
            "frontmatter bug declares 'priority', which Planning Document Format v2 does not define; a rewrite would drop it",
        ),
        (
            "  task_graph_status: ready\n",
            "  task_graph_status: ready\nagent_generated: true\n",
            "frontmatter agent_generated, agent_model and agent_date travel together: declare all three or none",
        ),
        (
            "owner: test\nsource:",
            "owner: test\n# reviewed\nsource:",
            "frontmatter line 8 is a YAML comment, which a rewrite would drop",
        ),
        (
            "    completion_evidence: null\n  - id: T002\n",
            "    notes: x\n    completion_evidence: null\n  - id: T002\n",
            "task T001 declares 'notes', which Planning Document Format v2 does not define; a rewrite would drop it",
        ),
        (
            "## Consequences\n",
            "## Appendix\n\nExtra.\n\n## Consequences\n",
            "heading '## Appendix' is not a section Planning Document Format v2 defines here",
        ),
        (
            "## Non-Goals\n",
            "## Constraints\n\nAgain.\n\n## Non-Goals\n",
            "heading 'Constraints' appears more than once",
        ),
        (
            "Agents executing this plan must:\n",
            "Agents executing this plan must:\n\n## Decision Log\n\nMisplaced.\n\n",
            "'## Decision Log' must not appear inside '# Execution Protocol'",
        ),
        (
            "<!-- TASK_GRAPH:END -->\n",
            "<!-- TASK_GRAPH:END -->\n\nA note.\n",
            "text directly under '# Task Graph' is not part of any section",
        ),
        (
            "## Source Material\n\n### Ticket\n",
            "## Source Material\n\n### Background\n\nNotes.\n\n### Ticket\n",
            "'Background': Source Material must open with '### Ticket' and then '### Discussion Summary'",
        ),
        (
            "### Completion Evidence\n\nPending.\n\n## T002",
            "### Notes\n\nA hand note.\n\n### Completion Evidence\n\nPending.\n\n## T002",
            "'Notes': Task Details holds no such subsection; a rewrite would drop it",
        ),
        (
            "\nParse representative v2 input.\n\n### Work Items",
            "\nParse representative v2 input, by hand.\n\n### Work Items",
            "Task Details for T001 differs from its task graph entry; run `planner fmt` to regenerate it",
        ),
        (
            "---\n\n# ADR:",
            "---\n\nPreamble.\n\n# ADR:",
            "text before the '# ADR:' heading is not part of any section",
        ),
        (
            "## Source Material\n\n### Ticket",
            "## Source Material\n\nAn introduction.\n\n### Ticket",
            "text directly under '## Source Material' is not part of any section",
        ),
        (
            "Depends on: none\n",
            "Depends on: none\n\nA hand note.\n",
            "text directly under '## T001 — Parse the v2 fixture' is not part of any section",
        ),
        (
            "# ADR: Format v2 cross-validator baseline\n",
            "# ADR: Format v2 cross-validator baseline\n\n### Loose\n",
            "'Loose': heading is outside any section the format defines",
        ),
        (
            "# Execution Protocol\n",
            "# Appendix\n\nNotes.\n\n# Execution Protocol\n",
            "heading '# Appendix' is not a section Planning Document Format v2 defines",
        ),
        (
            "## T002 — ",
            "## Notes — ",
            "'## Notes — Derive the downstream set' in Task Details names no task in the graph",
        ),
    ];

    #[test]
    fn stray_text_is_reported_wherever_the_model_has_no_place()
    -> Result<(), Box<dyn std::error::Error>> {
        for (find, replace, expected) in STRAY {
            let found = messages(&BASELINE.replacen(find, replace, 1))?;
            assert!(
                found.iter().any(|message| message == expected),
                "{expected}"
            );
        }
        Ok(())
    }

    #[test]
    fn graph_text_is_stray_when_the_markers_are_elsewhere() -> Result<(), Box<dyn std::error::Error>>
    {
        let plan = parse_markdown(BASELINE)?;
        let body_start = frontmatter_bounds(BASELINE).map_or(0, |(_, _, body)| body);
        let body = BASELINE.get(body_start..).unwrap_or_default();
        let mut diagnostics = Vec::new();
        Structure::new(body, None, &plan, &mut diagnostics).check();
        assert!(diagnostics.iter().any(|diagnostic| diagnostic.message
            == "text directly under '# Task Graph' is not part of any section"));
        Ok(())
    }
}
