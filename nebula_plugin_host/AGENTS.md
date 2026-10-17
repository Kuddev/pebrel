# Isolated plugin command host

- 本 crate 的 library 只放父子进程共同使用的协议；执行引擎只由 binary 使用。
- 产品依赖本 crate 时关闭默认 features，避免普通产品构建引入 Wasm 执行依赖。
- 只执行宿主传入的内存模块，不接受模块 URL、宿主文件路径或自带执行器配置。
- 保持 Extism 的默认 features 关闭、WASI 关闭、网络和文件注册关闭。新增能力需先完成父进程授权与消息协议设计。
- 当前是一进程一次纯数据调用，不常驻，不提供 Runtime/SSH/文件/网络调用。扩展产品范围以 `../nebula_app/src/plugins/BOUNDARIES.md` 为准。
- 输入、输出、错误和模块大小各自有边界；进程故障不得转换成成功结果。
