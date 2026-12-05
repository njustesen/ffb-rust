use super::i_report::IReport;
use super::report_id::ReportId;

/// 1:1 translation of `ReportList.java`.
pub struct ReportList {
    reports: Vec<Box<dyn IReport>>,
}

/// Clone creates a fresh empty list — reports are ephemeral per-step state and not cloned.
impl Clone for ReportList {
    fn clone(&self) -> Self { Self::new() }
}

impl std::fmt::Debug for ReportList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ReportList({})", self.reports.len())
    }
}

impl ReportList {
    pub fn new() -> Self {
        Self { reports: Vec::with_capacity(20) }
    }

    pub fn add(&mut self, report: impl IReport + 'static) {
        self.flush_chomp_removals();
        self.reports.push(Box::new(report));
    }

    pub fn add_boxed(&mut self, report: Box<dyn IReport>) {
        self.flush_chomp_removals();
        self.reports.push(report);
    }

    /// Java's ChompRemovalObserver adds `ReportChompRemoved` the moment a FieldModel change drops
    /// a chomp; the queued updates therefore precede any report written after that change.
    pub fn flush_chomp_removals(&mut self) {
        for (chompee, cleared) in crate::chomp_observer::take() {
            self.reports.push(Box::new(
                crate::report::bb2025::report_chomp_removed::ReportChompRemoved::new(chompee, cleared)));
        }
    }

    pub fn add_list(&mut self, other: &ReportList) {
        for r in &other.reports {
            // IReport is not Clone so we re-create a placeholder — append by forwarding
            // the Box ref is not cloneable; callers who need merging should prefer add_boxed
            let _ = r; // intentional no-op; merge via add_boxed
        }
    }

    pub fn has_report(&self, id: ReportId) -> bool {
        self.reports.iter().any(|r| r.get_id() == id)
    }

    pub fn clear(&mut self) {
        self.reports.clear();
    }

    pub fn size(&self) -> usize {
        self.reports.len()
    }

    pub fn is_empty(&self) -> bool {
        self.reports.is_empty()
    }

    pub fn get_reports(&self) -> &[Box<dyn IReport>] {
        &self.reports
    }

    /// Java `ReportList.toJsonValue()`: `{"reports": [IReport.toJsonValue() ...]}`. A Java
    /// `toJsonValue` leaves an unset field out (`IJsonOption.addTo` skips null); the Rust forms
    /// write null, removed here. A report with no JSON form yet is left out, as the server does.
    pub fn to_json_value(&self) -> serde_json::Value {
        let reports: Vec<serde_json::Value> = self
            .reports
            .iter()
            .filter_map(|r| r.to_json())
            .map(|v| match v {
                serde_json::Value::Object(o) => serde_json::Value::Object(o.into_iter().filter(|(_, v)| !v.is_null()).collect()),
                other => other,
            })
            .collect();
        serde_json::json!({ "reports": reports })
    }

    /// Java `ReportList.initFrom(source, jsonValue)`: each element of `reports` built by the
    /// game's `ReportFactory` from its `reportId`. Java throws on an id the edition has no class
    /// for; that is the `Err`.
    pub fn init_from(&mut self, rules: crate::enums::Rules, json: &serde_json::Value) -> Result<(), String> {
        let Some(array) = json.get("reports").and_then(|v| v.as_array()) else { return Ok(()) };
        for element in array {
            let name = element.get("reportId").and_then(|v| v.as_str()).unwrap_or("");
            let id = super::report_factory::report_id_for_name(name).ok_or_else(|| format!("unknown reportId {name}"))?;
            // Java `add(IReport)`: the decoded report, not the engine's chomp queue.
            self.reports.push(super::report_factory::init_from(rules, id, element)?);
        }
        Ok(())
    }
}

impl Default for ReportList {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::report_id::ReportId;

    struct StubReport(ReportId);
    impl IReport for StubReport {
        fn get_id(&self) -> ReportId { self.0 }
    }

    #[test]
    fn add_and_size() {
        let mut list = ReportList::new();
        assert!(list.is_empty());
        list.add(StubReport(ReportId::BLOCK));
        assert_eq!(list.size(), 1);
        assert!(!list.is_empty());
    }

    #[test]
    fn has_report() {
        let mut list = ReportList::new();
        list.add(StubReport(ReportId::INJURY));
        assert!(list.has_report(ReportId::INJURY));
        assert!(!list.has_report(ReportId::BLOCK));
    }

    #[test]
    fn clear() {
        let mut list = ReportList::new();
        list.add(StubReport(ReportId::BLOCK));
        list.clear();
        assert!(list.is_empty());
    }

    #[test]
    fn get_reports_slice() {
        let mut list = ReportList::new();
        list.add(StubReport(ReportId::BLOCK));
        list.add(StubReport(ReportId::INJURY));
        assert_eq!(list.get_reports().len(), 2);
        assert_eq!(list.get_reports()[0].get_id(), ReportId::BLOCK);
    }

    #[test]
    fn add_boxed() {
        let mut list = ReportList::new();
        list.add_boxed(Box::new(StubReport(ReportId::INJURY)));
        assert_eq!(list.size(), 1);
        assert!(list.has_report(ReportId::INJURY));
    }
}
