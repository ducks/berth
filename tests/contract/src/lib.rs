use freenet_stdlib::prelude::*;

struct Counter;

#[contract]
impl ContractInterface for Counter {
    fn validate_state(
        _: Parameters<'static>,
        state: State<'static>,
        _: RelatedContracts<'static>,
    ) -> Result<ValidateResult, ContractError> {
        Ok(if state.as_ref().len() == 1 {
            ValidateResult::Valid
        } else {
            ValidateResult::Invalid
        })
    }
    fn update_state(
        _: Parameters<'static>,
        state: State<'static>,
        changes: Vec<UpdateData<'static>>,
    ) -> Result<UpdateModification<'static>, ContractError> {
        let [mut value] = *state.as_ref() else {
            return Err(ContractError::InvalidState);
        };
        for change in changes {
            let bytes: &[u8] = match &change {
                UpdateData::State(s) => s.as_ref(),
                UpdateData::Delta(d) => d.as_ref(),
                _ => return Err(ContractError::InvalidUpdate),
            };
            let [n] = bytes else {
                return Err(ContractError::InvalidUpdate);
            };
            value = value.max(*n);
        }
        Ok(UpdateModification::valid(State::from(vec![value])))
    }
    fn summarize_state(
        _: Parameters<'static>,
        state: State<'static>,
    ) -> Result<StateSummary<'static>, ContractError> {
        Ok(StateSummary::from(state.as_ref().to_vec()))
    }
    fn get_state_delta(
        _: Parameters<'static>,
        state: State<'static>,
        _: StateSummary<'static>,
    ) -> Result<StateDelta<'static>, ContractError> {
        Ok(StateDelta::from(state.as_ref().to_vec()))
    }
}
