# zime-runtime

ZIME 输入法的跨平台运行时桥接层，连接纯只读核心算法引擎 [`zime-core`](https://github.com/Zhizhu0/zime-core) 与各平台输入法前端（如 [`zime4windows`](https://github.com/Zhizhu0/zime4windows)）。

## 核心职责

- **I/O 与零拷贝缓存**：负责词库/语言模型/词典包/Emoji 映射的文件加载、`lexicon.zlex` 缓存编译与 OS 内存映射（向 `zime-core` 提供只读 `ByteBuffer`）。
- **网络与扩展包管理**：跨平台 HTTP 传输抽象、镜像配置、`manifest.json` 校验与 SHA-256 更新检测、断点安全下载与热挂载。
- **用户词典与个性化管理**：持有可变 `UserProfile`，管理上屏自学习、自动保存与多画像隔离切换，并向 `zime-core` 构建不可变的 `Arc<UserLexiconView>`。
- **输入模式与交互状态机**：中英文输入模式、中英文符号模式、简繁体输出转换（基于 `zime-core::s2t`）、可配置单按修饰键/组合键快捷键、打字快速修改设置（内联设置候选）。
- **增量上下文管理**：对前端传入的页面元素做前缀指纹去重跳过，仅对新增元素做增量 `ContextIndex` 解析并无锁切换。
- **跨平台设置服务**：内建 `std::net::TcpListener` 设置页 HTTP API 与可视化前端 SPA。
