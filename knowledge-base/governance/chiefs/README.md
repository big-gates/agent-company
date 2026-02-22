# Chiefs Docs Guide

다중 chief 체계에서 문서 소유 경로를 분리해 책임 경계를 고정한다.

## 소유 경로

- `chief-tech`: `docs/chiefs/tech/`
- `chief-product`: `docs/chiefs/product/`
- `chief-design`: `docs/chiefs/design/`
- `chief-platform`: `docs/chiefs/platform/`
- `chief-business`: `docs/chiefs/business/`
- `chief-growth`(선택): `docs/chiefs/growth/`
- `chief-integration`(교차 조정): `docs/chiefs/shared/`

## 충돌 조정 규칙

- 타 chief 소유 경로를 직접 수정하지 않는다.
- 교차 변경은 먼저 `docs/chiefs/shared/decision-<YYYY-MM-DD>-<slug>.md`에 등록한다.
- `chief-integration`이 대안/영향/권고안을 정리하고 승인 경로를 확정한다.

