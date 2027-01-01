# 项目级 Agent 说明（Arke）

- 本仓库允许在 `.github/workflows/` 下保留 `build.yml`、`test.yml` 之外的 workflow。
- `.github/workflows/web.yml` 用于手动编译 `web/` 浏览器（WebAssembly）前端骨架：仅 `workflow_dispatch` 手动触发，`ubuntu-latest`，不使用 Docker，使用 `actions/cache` 缓存（失败也保存），产物用 `actions/upload-artifact` 上传。
- 以后进行任何修改时，**不得**以“仓库只保留两个 workflow”“编译 yaml 只构建 Windows AMD64”等旧约定为由删除、覆盖或禁用 `.github/workflows/web.yml`。
- 本条为项目级规则，与全局规则冲突时以本条为准；其余约定（中文提交信息、不擅自新建分支、未明确要求不 push 不触发 Action）不变。
