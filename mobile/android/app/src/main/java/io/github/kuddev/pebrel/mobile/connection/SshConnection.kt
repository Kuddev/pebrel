package io.github.kuddev.pebrel.mobile.connection

import io.github.kuddev.pebrel.ssh.NativeSshException
import io.github.kuddev.pebrel.ssh.RusshSession
import io.github.kuddev.pebrel.terminal.SessionTransport
import io.github.kuddev.pebrel.terminal.TerminalHistoryTransport
import java.io.Closeable
import java.io.InputStream
import java.io.OutputStream
import org.json.JSONObject

data class HostProfile(
    val id: String, val name: String, val address: String, val port: Int = 22,
    val user: String, val fingerprint: String = "",
    val icon: String = "term", val group: String = "development",
    val sessionMode: SshSessionMode = SshSessionMode.SHELL, val sessionName: String = "",
    val keyUri: String = "", val keyName: String = "",
)

/** Kotlin owns UI trust and lifetime; russh owns SSH negotiation and encrypted IO. */
class SshConnection(
    private val host: HostProfile,
    private val password: CharArray,
    private val verify: (HostProfile, String) -> Boolean,
    private val progress: (SshStage) -> Unit = {},
    private val keySource: (() -> ByteArray)? = null,
) : Closeable {
    private val guard = Any()
    @Volatile private var opened: RusshSession? = null
    private var closed = false
    private fun session(): RusshSession = opened ?: throw NativeSshException("CLOSED")

    fun connect() {
        var privateKey: ByteArray? = null
        try {
            if (host.keyUri.isNotBlank()) {
                privateKey = keySource?.invoke() ?: throw NativeSshException("KEY")
                if (privateKey.isEmpty()) throw NativeSshException("KEY")
            }
            val transport = synchronized(guard) {
                if (closed) throw NativeSshException("CLOSED")
                check(opened == null)
                val endpoint = parseSshEndpoint(host.address, host.user)
                RusshSession.create(endpoint.address, host.port, endpoint.user, password, host.fingerprint,
                    privateKey ?: byteArrayOf()).also { opened = it }
            }
            transport.connect({ progress(SshStage.valueOf(it)) }, { fingerprint -> verify(host, fingerprint) })
        } catch (error: Exception) {
            close()
            throw SshFailure(classifySshFailure(error), error)
        } finally { password.fill('\u0000'); privateKey?.fill(0) }
    }

    fun openShell(columns: Int, rows: Int, cellWidth: Int, cellHeight: Int) {
        progress(SshStage.OPENING_SHELL)
        val command = host.attachCommand()
        if (command == null) session().openShell(columns, rows, cellWidth, cellHeight)
        else session().openPtyExec(command, columns, rows, cellWidth, cellHeight)
    }
    fun openExec(command: String) {
        progress(SshStage.OPENING_SHELL)
        session().openExec(command)
    }
    fun openPtyExec(command: String, columns: Int, rows: Int, cellWidth: Int, cellHeight: Int) {
        progress(SshStage.OPENING_SHELL)
        session().openPtyExec(command, columns, rows, cellWidth, cellHeight)
    }
    fun probe() = session().probe()
    fun query(command: String): JSONObject {
        val result = session().query(command)
        return JSONObject().put("status", result.substringBefore('\n').toInt())
            .put("stdout", result.substringAfter('\n'))
    }
    fun input(stderr: Boolean = false): InputStream = session().input(stderr)
    fun output(): OutputStream = session().output
    fun resize(columns: Int, rows: Int, cellWidth: Int, cellHeight: Int) = session().resize(columns, rows, cellWidth, cellHeight)
    fun awaitExit(): Int = session().awaitExit()
    fun sftp(request: JSONObject): JSONObject = JSONObject(session().sftp(request.toString()))

    override fun close() {
        val transport = synchronized(guard) {
            closed = true
            password.fill('\u0000')
            opened.also { opened = null }
        }
        transport?.close()
    }
}

/** The terminal engine owns VT, IME and selection; the independent russh module supplies bytes. */
internal class SshTerminalTransport(private val connection: SshConnection, private val command: String? = null,
                                    private val historyControl: TmuxSessionControl? = null) : SessionTransport, TerminalHistoryTransport {
    private var stream: InputStream? = null
    override fun open(columns: Int, rows: Int, cellWidth: Int, cellHeight: Int) {
        connection.connect()
        if (command == null) connection.openShell(columns, rows, cellWidth, cellHeight)
        else connection.openPtyExec(historyControl?.command(command) ?: command, columns, rows, cellWidth, cellHeight)
    }
    override fun input(): InputStream = stream ?: (historyControl?.input(connection.input()) ?: connection.input()).also { stream = it }
    override fun scrollHistory(lines: Int): Boolean = historyControl?.scroll(lines) ?: false
    override fun applicationScrolled() { historyControl?.applicationScrolled() }
    override fun returnToLiveInput() { historyControl?.returnToInput() }
    override fun output(): OutputStream = connection.output()
    override fun resize(columns: Int, rows: Int, cellWidth: Int, cellHeight: Int) = connection.resize(columns, rows, cellWidth, cellHeight)
    override fun awaitExit(): Int = connection.awaitExit()
    override fun close() = connection.close()
}
