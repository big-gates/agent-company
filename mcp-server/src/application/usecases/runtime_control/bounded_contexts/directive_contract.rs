use crate::{application::errors::ApplicationError, domain::runtime::entities::WorkTask};

pub(in crate::application::usecases::runtime_control) fn merge_instruction_with_structured_fields(
    instruction: &str,
    fields: &super::super::DirectiveStructuredFields,
) -> String {
    let mut lines = vec![instruction.trim().to_string()];

    if let Some(goal) = fields
        .goal
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        lines.push(format!(
            "goal: {}",
            super::super::truncate_with_ellipsis(goal, 220)
        ));
    }
    if !fields.target_files.is_empty() {
        lines.push(format!(
            "targetFiles: {}",
            summarize_structured_field_list(&fields.target_files, 8, 120)
        ));
    }
    if !fields.verification_commands.is_empty() {
        lines.push(format!(
            "verificationCommands: {}",
            summarize_structured_field_list(&fields.verification_commands, 8, 140)
        ));
    }
    if !fields.non_goals.is_empty() {
        lines.push(format!(
            "nonGoals: {}",
            summarize_structured_field_list(&fields.non_goals, 6, 140)
        ));
    }
    if let Some(mode) = fields.work_execution_mode.as_deref() {
        lines.push(format!("workExecutionMode: {}", mode));
    }

    lines.join("\n")
}

pub(in crate::application::usecases::runtime_control) fn enforce_feature_development_structured_fields(
    mut fields: super::super::DirectiveStructuredFields,
) -> super::super::DirectiveStructuredFields {
    if fields
        .goal
        .as_deref()
        .map(|value| value.trim().is_empty())
        .unwrap_or(true)
    {
        fields.goal =
            Some("반복 정책 문구 정리가 아닌 실제 기능 개발 결과를 완료한다.".to_string());
    }
    if fields.target_files.is_empty() {
        fields.target_files = vec!["mcp-server/src/**".to_string(), "web/src/**".to_string()];
    }
    if fields.verification_commands.is_empty() {
        fields.verification_commands = vec![
            "npm -C web run -s typecheck".to_string(),
            "cargo test -q -p mcp-server".to_string(),
        ];
    }
    if fields.non_goals.is_empty() {
        fields
            .non_goals
            .push("정책 문구/산출물만 반복 수정하고 기능 변경 없이 종료하지 않는다.".to_string());
    } else {
        super::super::push_unique_structured_value(
            &mut fields.non_goals,
            "정책 문구/산출물만 반복 수정하고 기능 변경 없이 종료하지 않는다.",
            6,
            180,
        );
    }

    fields
}

pub(in crate::application::usecases::runtime_control) fn validate_required_structured_fields(
    fields: &super::super::DirectiveStructuredFields,
) -> Result<(), ApplicationError> {
    let missing = missing_required_structured_fields(fields);
    if missing.is_empty() {
        return Ok(());
    }

    Err(ApplicationError::Validation(format!(
        "지시 실행 차단: 구조화 필수 필드가 누락되었습니다. missing={} (워크디렉터리 분석으로도 보강할 수 없었습니다. instruction에 코드 변경 범위와 검증 조건을 더 구체적으로 적어 주세요.)",
        missing.join(", ")
    )))
}

pub(in crate::application::usecases::runtime_control) fn validate_task_required_structured_fields(
    task: &WorkTask,
) -> Result<(), String> {
    let fields = super::super::DirectiveStructuredFields {
        goal: task.goal.clone(),
        target_files: task.target_files.clone(),
        verification_commands: task.verification_commands.clone(),
        non_goals: task.non_goals.clone(),
        work_execution_mode: task.work_execution_mode.clone(),
    };
    let missing = missing_required_structured_fields(&fields);
    if missing.is_empty() {
        return Ok(());
    }

    Err(format!(
        "failureKind=DirectiveFieldMissing task 실행 차단: structured fields 누락. missing={}",
        missing.join(", ")
    ))
}

pub(in crate::application::usecases::runtime_control) fn build_directive_based_dod(
    fields: &super::super::DirectiveStructuredFields,
    force_feature_conversion: bool,
) -> Vec<String> {
    let mut dod = Vec::<String>::new();
    let has_explicit_execution_contract =
        !fields.target_files.is_empty() || !fields.verification_commands.is_empty();

    if let Some(goal) = fields
        .goal
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        dod.push(format!(
            "목표 달성: {}",
            super::super::truncate_with_ellipsis(goal, 140)
        ));
    }

    if !fields.target_files.is_empty() {
        dod.push(format!(
            "대상 파일 변경 완료: {}",
            summarize_structured_field_list(&fields.target_files, 4, 80)
        ));
    } else if force_feature_conversion {
        dod.push("코드 변경 범위를 명시하고 대상 소스 파일 수정을 완료한다.".to_string());
    } else {
        dod.push("작업 범위와 기대 결과를 산출물 및 최종 보고에 명시한다.".to_string());
    }

    if !fields.verification_commands.is_empty() {
        dod.push(format!(
            "검증 명령 통과: {}",
            summarize_structured_field_list(&fields.verification_commands, 3, 90)
        ));
    } else if has_explicit_execution_contract || force_feature_conversion {
        dod.push("검증 명령을 최소 1개 이상 실행하고 결과를 보고한다.".to_string());
    } else {
        dod.push("필요한 확인 절차(분석/리뷰/테스트 등)를 선택해 결과를 보고한다.".to_string());
    }

    if !fields.non_goals.is_empty() {
        dod.push(format!(
            "비범위 준수: {}",
            summarize_structured_field_list(&fields.non_goals, 3, 90)
        ));
    }

    if force_feature_conversion {
        dod.push("정책 문구 반복이 아닌 기능 개발 산출물(코드+검증)로 완료한다.".to_string());
    }

    if has_explicit_execution_contract || force_feature_conversion {
        super::super::push_unique_structured_value(
            &mut dod,
            "프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경(artifact-only 금지)",
            8,
            180,
        );
        super::super::push_unique_structured_value(
            &mut dod,
            "빌드·테스트 검증 명령이 모두 통과할 것(실패 시 원인 수정 후 재실행)",
            8,
            180,
        );
    }

    while dod.len() < 3 {
        dod.push("Chief->Lead->Member 실행 및 REVIEW 근거를 산출물로 남긴다.".to_string());
    }

    dod
}

pub(in crate::application::usecases::runtime_control) fn merge_instruction_with_forced_feature_conversion(
    instruction: &str,
    fields: &super::super::DirectiveStructuredFields,
) -> String {
    let mut lines = vec![instruction.trim().to_string()];

    if !fields.target_files.is_empty() {
        lines.push(format!(
            "scope={}",
            summarize_structured_field_list(&fields.target_files, 6, 120)
        ));
    }
    if !fields.verification_commands.is_empty() {
        lines.push(format!(
            "verification={}",
            summarize_structured_field_list(&fields.verification_commands, 6, 140)
        ));
    }
    if !fields.non_goals.is_empty() {
        lines.push(format!(
            "nonGoals={}",
            summarize_structured_field_list(&fields.non_goals, 4, 140)
        ));
    }
    if let Some(mode) = fields.work_execution_mode.as_deref() {
        lines.push(format!("workExecutionMode={}", mode));
    }
    lines.push("featureConversion=true".to_string());

    lines.join("\n")
}

fn missing_required_structured_fields(
    fields: &super::super::DirectiveStructuredFields,
) -> Vec<&'static str> {
    let mut missing = Vec::<&'static str>::new();
    if fields
        .goal
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .is_none()
    {
        missing.push("goal");
    }
    if fields.target_files.is_empty() {
        missing.push("targetFiles");
    }
    if fields.verification_commands.is_empty() {
        missing.push("verificationCommands");
    }
    if fields.non_goals.is_empty() {
        missing.push("nonGoals");
    }
    missing
}

fn summarize_structured_field_list(
    values: &[String],
    max_items: usize,
    max_chars: usize,
) -> String {
    values
        .iter()
        .take(max_items)
        .map(|value| super::super::truncate_with_ellipsis(value, max_chars))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::{
        build_directive_based_dod, enforce_feature_development_structured_fields,
        merge_instruction_with_structured_fields, validate_required_structured_fields,
        validate_task_required_structured_fields,
    };
    use crate::domain::runtime::entities::WorkTask;

    fn empty_fields() -> super::super::super::DirectiveStructuredFields {
        super::super::super::DirectiveStructuredFields {
            goal: None,
            target_files: vec![],
            verification_commands: vec![],
            non_goals: vec![],
            work_execution_mode: None,
        }
    }

    #[test]
    fn enforce_feature_development_structured_fields_adds_defaults() {
        let fields = enforce_feature_development_structured_fields(empty_fields());
        assert!(fields.goal.is_some());
        assert!(!fields.target_files.is_empty());
        assert!(!fields.verification_commands.is_empty());
        assert!(!fields.non_goals.is_empty());
    }

    #[test]
    fn validate_required_structured_fields_rejects_missing_fields() {
        let result = validate_required_structured_fields(&empty_fields());
        assert!(result.is_err());
    }

    #[test]
    fn validate_task_required_structured_fields_rejects_empty_task_structured_fields() {
        let task = WorkTask {
            work_id: "work-1".to_string(),
            title: "sample".to_string(),
            dod: vec![],
            goal: None,
            target_files: vec![],
            verification_commands: vec![],
            non_goals: vec![],
            work_execution_mode: None,
            assignee: "chief".to_string(),
            status: "pending".to_string(),
            directive_id: None,
            risk_level: None,
            due_by: None,
            execution_mode: None,
        };
        assert!(validate_task_required_structured_fields(&task).is_err());
    }

    #[test]
    fn build_directive_based_dod_always_contains_hard_guards() {
        let mut fields = empty_fields();
        fields.goal = Some("결제 오류 수정".to_string());
        fields.target_files = vec!["mcp-server/src/payment/mod.rs".to_string()];
        fields.verification_commands = vec!["cargo test -q -p mcp-server".to_string()];
        fields.non_goals = vec!["문서만 수정하지 않는다.".to_string()];

        let dod = build_directive_based_dod(&fields, true);
        assert!(
            dod.iter()
                .any(|item| item.contains("프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경"))
        );
        assert!(
            dod.iter()
                .any(|item| item.contains("빌드·테스트 검증 명령이 모두 통과할 것"))
        );
        assert!(
            dod.iter()
                .any(|item| item.contains("정책 문구 반복이 아닌 기능 개발 산출물"))
        );
    }

    #[test]
    fn build_directive_based_dod_skips_code_change_guards_without_execution_contract() {
        let mut fields = empty_fields();
        fields.goal = Some("프로젝트 분석 결과 정리".to_string());

        let dod = build_directive_based_dod(&fields, false);
        assert!(
            !dod.iter()
                .any(|item| item.contains("프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경"))
        );
        assert!(
            !dod.iter()
                .any(|item| item.contains("빌드·테스트 검증 명령이 모두 통과할 것"))
        );
        assert!(
            dod.iter()
                .any(|item| item.contains("작업 범위와 기대 결과"))
        );
        assert!(dod.iter().any(|item| item.contains("필요한 확인 절차")));
    }

    #[test]
    fn merge_instruction_with_structured_fields_includes_structured_lines() {
        let mut fields = empty_fields();
        fields.goal = Some("결제 안정화".to_string());
        fields.target_files = vec!["mcp-server/src/**".to_string()];
        fields.verification_commands = vec!["cargo test -q -p mcp-server".to_string()];
        fields.non_goals = vec!["문서만 수정하지 않는다.".to_string()];

        let merged = merge_instruction_with_structured_fields("결제 오류 수정", &fields);
        assert!(merged.contains("goal:"));
        assert!(merged.contains("targetFiles:"));
        assert!(merged.contains("verificationCommands:"));
        assert!(merged.contains("nonGoals:"));
    }
}
