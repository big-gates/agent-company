---
domain: operations
audience: [chief, lead, member]
keywords: [terminal,session,management]
last-updated: 2026-03-01
---
# 에이전트 터미널 세션 관리 표준

## 1) 목적

- 여러 에이전트가 동시에 작업할 때 터미널/브랜치/작업공간 충돌을 방지한다.
- 세션 단위 실행 책임을 명확히 남겨 추적성과 복구 가능성을 확보한다.

## 2) 적용 범위

- `chief`, `lead`, `member` 전 역할 공통 적용
- 로컬 터미널, SSH 터미널, CI 셸 세션 포함

## 3) 세션 식별자(필수)

세션 시작 전 아래 값을 반드시 설정한다.

```bash
export AGENT_ID="<agent-id>"      # 예: chief-tech-1
export ROLE="<chief|lead|member>" # 소문자 고정
export WORK_ID="<work-id>"        # 예: landing-auth-r2
export ASSIGNED_NAME="<name>"     # 선택, 커밋 서명용
export BASE_REF="${BASE_REF:-origin/main}" # worktree 기준 브랜치 고정
```

제약:

- `agent-id`, `work-id`는 `a-z`, `0-9`, `-`만 사용
- `ROLE`은 `chief|lead|member` 중 하나만 허용

## 4) 표준 경로와 네이밍

OS별 기본 경로:

```bash
# macOS
export WORKTREE_BASE="${WORKTREE_BASE:-/private/tmp/agent-company-worktrees}"

# Linux
# export WORKTREE_BASE="${WORKTREE_BASE:-/tmp/agent-company-worktrees}"
```

Windows PowerShell 예시:

```powershell
$env:WORKTREE_BASE = "$env:TEMP\\agent-company-worktrees"
```

세션 공통 변수:

```bash
export SESSION_KEY="${ROLE}-${AGENT_ID}-${WORK_ID}"
export SESSION_DIR="$WORKTREE_BASE/$AGENT_ID/$WORK_ID"
export LOCK_DIR="$WORKTREE_BASE/.locks/$SESSION_KEY"
export LOG_FILE="$WORKTREE_BASE/.logs/${SESSION_KEY}.log"
export LOCK_TTL_SEC="${LOCK_TTL_SEC:-7200}"
export FORCE_STALE_UNLOCK="${FORCE_STALE_UNLOCK:-0}" # 1이면 강제 stale 해제 시도
```

원칙:

- `1 세션 = 1 work-id`
- 동일 `SESSION_KEY` 동시 실행 금지
- 로그 파일은 세션 종료 전까지 유지

## 5) 세션 시작 절차

### 5-1. Preflight

입력값 검증 + lock 선점 + 자동 정리 핸들러 등록:

```bash
case "$ROLE" in
  chief|lead|member) ;;
  *) echo "[BLOCK] ROLE 허용값 위반: $ROLE"; exit 1 ;;
esac

[[ "$AGENT_ID" =~ ^[a-z0-9-]+$ ]] || { echo "[BLOCK] AGENT_ID 형식 위반"; exit 1; }
[[ "$WORK_ID"  =~ ^[a-z0-9-]+$ ]] || { echo "[BLOCK] WORK_ID 형식 위반"; exit 1; }

mkdir -p "$WORKTREE_BASE/.locks" "$WORKTREE_BASE/.logs"
mkdir "$LOCK_DIR" || { echo "[BLOCK] 이미 실행 중인 세션: $SESSION_KEY"; exit 1; }

cleanup() {
  rm -rf "$LOCK_DIR"
}
trap cleanup EXIT INT TERM

LOCK_META="$LOCK_DIR/meta.env"
{
  echo "pid=$$"
  echo "lock_host=$(hostname)"
  echo "start_epoch=$(date +%s)"
  echo "start_ts=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "work_id=$WORK_ID"
  echo "agent_id=$AGENT_ID"
} > "$LOCK_META"
```

`mkdir` lock 획득 실패 시 즉시 종료한다.

### 5-2. 작업공간 생성(Git 저장소인 경우)

```bash
git rev-parse --is-inside-work-tree >/dev/null 2>&1 || {
  echo "[BLOCK] Git 저장소가 아님. 격리 폴더 모드로 전환 필요"; exit 1;
}

git fetch origin
mkdir -p "$WORKTREE_BASE/$AGENT_ID"
git worktree add "$SESSION_DIR" -b "agent/$AGENT_ID/$WORK_ID" "$BASE_REF"
```

### 5-3. 터미널 세션 실행

`tmux` 사용 시:

```bash
tmux new -d -s "$SESSION_KEY" "cd '$SESSION_DIR' && exec zsh"
tmux attach -t "$SESSION_KEY"
```

`tmux` 미사용 시:

- 현재 셸의 작업 디렉터리를 `SESSION_DIR`로 고정한다.
- 세션 로그는 `tee -a "$LOG_FILE"`로 수집한다.

## 6) 세션 운영 규칙

- 세션당 하나의 Plan 체크리스트 항목만 `in_progress`로 둔다.
- 범위 변경, P1 위험 발견 시 즉시 상태를 `BLOCKED`로 전환한다.
- 30분 이상 무출력 상태면 `IDLE`로 표시하고 원인을 기록한다.
- 명령 실행 결과 중 실패 로그를 삭제/축약하지 않는다.

세션 상태 기록 형식(필수):

```text
[YYYY-MM-DD HH:MM] STATUS=<RUNNING|BLOCKED|IDLE|CLOSED> WORK_ID=<work-id> NOTE=<요약>
```

## 7) 종료 및 정리 절차

정상 종료:

```bash
git -C "$SESSION_DIR" status -sb
git -C "$SESSION_DIR" log -1 --pretty=%B | tail -n 1
# cleanup trap으로 lock 자동 정리
```

비정상 종료 복구:

```bash
if [ -d "$LOCK_DIR" ]; then
  current_host="$(hostname)"
  lock_host="$(awk -F= '/^(lock_host|host)=/{print $2; exit}' "$LOCK_DIR/meta.env" 2>/dev/null)"
  lock_pid="$(awk -F= '/^pid=/{print $2}' "$LOCK_DIR/meta.env" 2>/dev/null)"
  lock_start_epoch="$(awk -F= '/^start_epoch=/{print $2}' "$LOCK_DIR/meta.env" 2>/dev/null)"
  now_epoch="$(date +%s)"
  lock_age_sec="$((now_epoch - ${lock_start_epoch:-0}))"

  if [ -n "$lock_host" ] && [ "$lock_host" != "$current_host" ] && [ "$FORCE_STALE_UNLOCK" != "1" ]; then
    echo "[BLOCK] 타 호스트 lock: lock_host=$lock_host current_host=$current_host"
    echo "[ACTION] Chief+Lead 승인 후 FORCE_STALE_UNLOCK=1로만 강제 해제 가능"
    exit 1
  fi

  if [ -n "$lock_pid" ] && kill -0 "$lock_pid" 2>/dev/null; then
    echo "[BLOCK] 활성 세션 lock: pid=$lock_pid host=${lock_host:-unknown} age=${lock_age_sec}s"
    exit 1
  fi

  if [ "$lock_age_sec" -lt "$LOCK_TTL_SEC" ] && [ "$FORCE_STALE_UNLOCK" != "1" ]; then
    echo "[BLOCK] TTL 미경과 lock: age=${lock_age_sec}s ttl=${LOCK_TTL_SEC}s"
    exit 1
  fi

  echo "[WARN] stale lock 후보: $LOCK_DIR age=${lock_age_sec}s"
  if [ "$FORCE_STALE_UNLOCK" = "1" ]; then
    echo "[ACTION] 강제 해제 모드: Chief+Lead 승인 확인 후 제거"
  else
    echo "[ACTION] Lead 승인 후 lock 제거 가능: rm -rf \"$LOCK_DIR\""
  fi
fi
```

stale lock 회수 기준:

- `lock_pid` 프로세스가 살아 있으면 TTL과 무관하게 항상 차단한다.
- `lock_host != current_host`이면 기본 차단하고, `FORCE_STALE_UNLOCK=1` + Chief/Lead 공동 승인 시에만 강제 해제를 허용한다.
- 일반 해제는 `lock_age_sec >= LOCK_TTL_SEC` + 담당 `lead` 승인일 때만 허용한다.

## 8) 역할별 세션 책임

### Chief

- 세션 목적: 승인/리스크 판정/우선순위 조정
- 필수 기록: 승인 근거, 중단 결정 사유, 후속 조건

### Lead

- 세션 목적: 계획 고정/작업 배분/리뷰 판정
- 필수 기록: 배정 현황, 리뷰 결과, 에스컬레이션 여부

### Member

- 세션 목적: 구현/검증/증빙 수집
- 필수 기록: 실행 명령, 테스트 결과, 실패 재현 경로

## 9) 금지 사항

- 동일 세션에서 서로 다른 `work-id`를 교차 수행
- lock 없이 임의 병렬 세션 실행
- 타 에이전트 세션 디렉터리에서 직접 커밋
- 종료 정리 없이 lock을 남겨 다음 작업을 차단하는 행위
- `BASE_REF`를 생략해 현재 HEAD 기준으로 임의 worktree 생성하는 행위
- 활성 `lock_pid`를 TTL 기준으로 임의 해제하는 행위

## 10) 운영 점검 명령

```bash
# 세션 lock 목록
find "$WORKTREE_BASE/.locks" -maxdepth 1 -mindepth 1 -type d | sort

# 에이전트별 작업공간 목록
find "$WORKTREE_BASE" -maxdepth 3 -mindepth 3 -type d | sort

# 고아 worktree 확인 (Git 저장소 루트에서 실행)
git worktree list
```
