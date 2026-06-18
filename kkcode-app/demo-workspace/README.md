# KKcode 에이전트 생태계

> Theia 셸 위에서 도는 내 전용 에이전트 IDE 스파이크

## 이 IDE가 다루는 것

- 📝 **코드 & 다양한 파일** — Monaco 에디터 + open-vsx 확장
- 🌐 **웹** — 인-IDE 미니 브라우저
- 👁 **미리보기** — 지금 보고 있는 이 문서가 그 예시
- 🤖 **에이전트** — `kkcode-core` + CLI (API 키 없음)

## 모델은 CLI 구독으로

| Provider | 방식 | 키 |
|----------|------|----|
| claude   | CLI subprocess | ❌ |
| codex    | CLI subprocess | ❌ |
| gemini   | CLI subprocess | ❌ |

```rust
// kkcode-core: 모델 = CLI를 띄운다 (HTTP API 아님)
Command::new("claude").arg("-p").arg("--output-format").arg("stream-json").spawn();
```

만든 사람의 핵심 원칙: **셸은 Theia에서 빌려오고, 에이전트와 모델은 내 것.**

[Theia 공식 문서](https://theia-ide.org)
