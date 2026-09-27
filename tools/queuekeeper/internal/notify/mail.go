package notify

import (
	"context"
	"crypto/tls"
	"encoding/base64"
	"errors"
	"fmt"
	"mime"
	"net"
	"net/smtp"
	"strings"
	"time"

	"queuekeeper/internal/runner"
)

func SendMail(ctx context.Context, c runner.MailConfig, event runner.Event) error {
	return sendMail(ctx, c, event, &tls.Config{ServerName: c.Host, MinVersion: tls.VersionTLS12})
}

func sendMail(ctx context.Context, c runner.MailConfig, event runner.Event, tlsConfig *tls.Config) error {
	if !c.Enabled {
		return errors.New("请先启用邮件提醒并保存 SMTP 设置")
	}
	if err := c.Validate(); err != nil {
		return err
	}
	ctx, cancel := context.WithTimeout(ctx, 15*time.Second)
	defer cancel()
	address := net.JoinHostPort(c.Host, fmt.Sprint(c.Port))
	dialer := &net.Dialer{Timeout: 8 * time.Second}
	var conn net.Conn
	var err error
	if c.Security == "tls" {
		conn, err = (&tls.Dialer{NetDialer: dialer, Config: tlsConfig}).DialContext(ctx, "tcp", address)
	} else {
		conn, err = dialer.DialContext(ctx, "tcp", address)
	}
	if err != nil {
		return errors.New("SMTP 连接失败，请检查主机、端口和 TLS 设置")
	}
	defer conn.Close()
	deadline, _ := ctx.Deadline()
	if err := conn.SetDeadline(deadline); err != nil {
		return errors.New("SMTP 超时设置失败")
	}
	// 关闭连接同时中断 SMTP 问候、AUTH 和 DATA，退出时不等待服务器慢响应。
	stop := context.AfterFunc(ctx, func() { _ = conn.Close() })
	defer stop()
	client, err := smtp.NewClient(conn, c.Host)
	if err != nil {
		return errors.New("SMTP 问候失败")
	}
	defer client.Close()
	if c.Security == "starttls" {
		if ok, _ := client.Extension("STARTTLS"); !ok {
			return errors.New("SMTP 服务器未提供 STARTTLS")
		}
		if err := client.StartTLS(tlsConfig); err != nil {
			return errors.New("SMTP STARTTLS 握手失败")
		}
	}
	if err := client.Auth(smtp.PlainAuth("", c.Username, c.Password, c.Host)); err != nil {
		return errors.New("SMTP 认证失败，请检查账号、授权码及 AUTH PLAIN 支持")
	}
	if err := client.Mail(c.From); err != nil {
		return errors.New("SMTP 发件人未被接受")
	}
	if err := client.Rcpt(c.To); err != nil {
		return errors.New("SMTP 收件人未被接受")
	}
	writer, err := client.Data()
	if err != nil {
		return errors.New("SMTP DATA 被拒绝")
	}
	_, err = writer.Write([]byte(mailMessage(c, event)))
	if err != nil {
		return errors.New("SMTP 邮件内容发送中断")
	}
	if err := writer.Close(); err != nil {
		return errors.New("SMTP 服务器未确认接收邮件")
	}
	// DATA 的 250 响应表示服务器接受；QUIT 失败不把已接受的邮件再投递一遍。
	_ = client.Quit()
	return nil
}

func mailMessage(c runner.MailConfig, event runner.Event) string {
	subject := "QueueKeeper · " + event.Channel + " " + event.Message
	body := "QueueKeeper\r\n\r\n渠道：" + event.Channel + "\r\n状态：" + event.Message +
		"\r\n时间：" + event.At.Local().Format("2006-01-02 15:04:05 MST") + "\r\n\r\n在程序中查看实时状态。\r\n"
	encoded := base64.StdEncoding.EncodeToString([]byte(body))
	var lines strings.Builder
	for len(encoded) > 76 {
		lines.WriteString(encoded[:76] + "\r\n")
		encoded = encoded[76:]
	}
	lines.WriteString(encoded + "\r\n")
	return "From: " + c.From + "\r\nTo: " + c.To + "\r\nSubject: " + mime.QEncoding.Encode("UTF-8", subject) +
		"\r\nDate: " + time.Now().Format(time.RFC1123Z) + "\r\nMIME-Version: 1.0\r\n" +
		"Content-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n" + lines.String()
}
