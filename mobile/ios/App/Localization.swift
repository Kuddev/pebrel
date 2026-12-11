import Foundation

enum L10n {
    static var isChinese: Bool {
        Locale.preferredLanguages.first?.lowercased().hasPrefix("zh") == true
    }

    static func t(_ zh: String, _ en: String) -> String {
        isChinese ? zh : en
    }

    static var workspace: String { t("工作区", "Workspace") }
    static var devices: String { t("设备", "Devices") }
    static var settings: String { t("设置", "Settings") }
    static var sessions: String { t("会话", "Sessions") }
    static var allSessions: String { t("全部会话", "All sessions") }
    static var sshHosts: String { t("SSH 主机", "SSH Hosts") }
    static var computers: String { t("电脑", "Computers") }
    static var newConnection: String { t("新建连接", "New connection") }
    static var connectComputer: String { t("连接电脑", "Connect computer") }
    static var connectComputerHint: String { t("扫码、输入 8 位配对码或发现局域网内的电脑", "Scan QR, enter an 8-digit pairing code, or discover nearby computers") }
    static var addSshHost: String { t("添加 SSH 主机", "Add SSH host") }
    static var addSshHostHint: String { t("通过密码或私钥连接远端 Linux / macOS 主机", "Connect to a remote Linux or macOS host with password or key") }
    static var deployRelay: String { t("部署中转", "Deploy relay") }
    static var deployRelayHint: String { t("在自己的服务器上部署加密中转，外出也能连接电脑", "Host an encrypted relay on your own server for remote desktop access") }
    static var emptyTitle: String { t("还没有会话或主机", "No sessions or hosts yet") }
    static var emptyMessage: String { t("连接已配对的电脑，或添加一台 SSH 主机开始工作。", "Connect a paired computer or add an SSH host to get started.") }
    static var noSessions: String { t("当前没有活跃会话，轻点下方主机即可连接。", "No active sessions. Tap a host below to connect.") }
    static var noHosts: String { t("还没有保存的 SSH 主机。", "No saved SSH hosts yet.") }
    static var noComputers: String { t("还没有配对的电脑。", "No paired computers yet.") }
    static var online: String { t("在线", "Online") }
    static var offline: String { t("离线", "Offline") }
    static var connected: String { t("已连接", "Connected") }
    static var connecting: String { t("正在连接…", "Connecting…") }
    static var reconnecting: String { t("正在重连，草稿已保留", "Reconnecting — draft preserved") }
    static var disconnected: String { t("已断开", "Disconnected") }
    static var cancel: String { t("取消", "Cancel") }
    static var save: String { t("保存", "Save") }
    static var connect: String { t("连接", "Connect") }
    static var reconnect: String { t("重新连接", "Reconnect") }
    static var closeSession: String { t("关闭会话", "Close session") }
    static var edit: String { t("编辑", "Edit") }
    static var delete: String { t("删除", "Delete") }
    static var previewDemo: String { t("打开演示会话", "Open demo session") }
}
