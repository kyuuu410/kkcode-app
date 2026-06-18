# KKcode

에이전트 특화 개발툴 — **Eclipse Theia 셸 위에서 동작하는 개인용 AI-native IDE**.

셸(에디터·터미널·LSP·디버그·미리보기·웹브라우저)은 Theia에서 빌려오고,
에이전트와 모델은 전부 직접 만든 `kkcode-core`가 담당한다.
모델은 `claude`/`codex`/`gemini` **CLI를 subprocess로 실행** — API 키 없음, 구독으로 동작.

## 구조

```text
kkcode-core/        UI-agnostic Rust 엔진 (에이전트 런타임·세션·메모리·권한·승인·MCP·CLI 실행)
kkcode-app/         Theia 기반 앱 (셸 + KKcode 확장). theia-spike에서 출발.
kkcode-product/     제품 설계/결정 문서
salvage/            구 Code-OSS 포크에서 살려낸 Agent Console UI (Theia 확장으로 포팅 예정)
```

## 방향

구 Tauri 프로토타입 / Code-OSS 포크 → **Theia로 전환**.
`kkcode-core`를 UI-agnostic하게 만들어 둔 덕분에 셸만 갈아끼우고 엔진은 그대로 이식.

## 다음 단계 (요약)

1. `kkcode-core-host` 띄워 :47851 동작 확인
2. `kkcode-app`에 KKcode Theia 확장 스캐폴드 → 호스트 spawn + NDJSON 이벤트 중계
3. `salvage/`의 Agent Console UI를 Theia 웹뷰로 포팅
4. `FileChanged` → 에디터 surfacing, 이어서 웹/미리보기/승인

자세한 빌드/실행은 `kkcode-app/SETUP.md` 참고.
