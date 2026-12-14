/// 1:1 translation of upstream `com.fumbbl.ffb.server.step.generator.bb2025.IllCarryYou` (after
/// 3.2.0; §U1.5 ILL_CARRY_YOU, 0909): the single ILL_CARRY_YOU step.
use crate::step::framework::StepId;
use crate::step::generator::sequence::{Sequence, SequenceStep};

pub struct IllCarryYou;

impl IllCarryYou {
    pub fn build_sequence() -> Vec<SequenceStep> {
        let mut seq = Sequence::new();
        seq.add(StepId::IllCarryYou, vec![]);
        seq.build_logged("push illCarryYouSequence onto stack")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0909 generator/bb2025/IllCarryYou.java:18-19.
    #[test]
    fn one_ill_carry_you_step() {
        let steps = IllCarryYou::build_sequence();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].step_id, StepId::IllCarryYou);
    }
}
