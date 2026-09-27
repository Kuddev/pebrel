package notify

import (
	"bufio"
	"context"
	"crypto/tls"
	"crypto/x509"
	"encoding/base64"
	"fmt"
	"io"
	"net"
	"net/http/httptest"
	"net/mail"
	"strconv"
	"strings"
	"testing"
	"time"

	"queuekeeper/internal/runner"
)

func TestMailTLSAndSTARTTLSFixture(t *testing.T) {
	certServer := httptest.NewTLSServer(nil)
	certificate := certServer.TLS.Certificates[0]
	pool := x509.NewCertPool()
	pool.AddCert(certServer.Certificate())
	certServer.Close()
	for _, security := range []string{"tls", "starttls"} {
		t.Run(security, func(t *testing.T) {
			listener, err := net.Listen("tcp", "127.0.0.1:0")
			if err != nil {
				t.Fatal(err)
			}
			defer listener.Close()
			messages := make(chan string, 1)
			finished := make(chan error, 1)
			go func() { finished <- smtpFixture(listener, security, certificate, messages) }()
			host, portText, _ := net.SplitHostPort(listener.Addr().String())
			port, _ := strconv.Atoi(portText)
			c := runner.MailConfig{Enabled: true, Host: host, Port: port, Security: security, Username: "user", Password: "PASSWORD", From: "from@example.test", To: "to@example.test"}
			ctx, cancel := context.WithTimeout(context.Background(), 4*time.Second)
			defer cancel()
			text := "400 规则成功（本次未取得模型输出），进入 2 秒保活"
			if security == "starttls" {
				text = "200 模型验证成功，进入 2 秒保活"
			}
			err = sendMail(ctx, c, runner.Event{At: time.Now(), Channel: "开发渠道", Message: text}, &tls.Config{RootCAs: pool, ServerName: host, MinVersion: tls.VersionTLS12})
			if err != nil {
				t.Fatal(err)
			}
			if err := <-finished; err != nil {
				t.Fatal(err)
			}
			message, err := mail.ReadMessage(strings.NewReader(<-messages))
			if err != nil {
				t.Fatal(err)
			}
			body, _ := io.ReadAll(base64.NewDecoder(base64.StdEncoding, message.Body))
			if !strings.Contains(string(body), "开发渠道") || !strings.Contains(string(body), text) || strings.Contains(string(body), "PASSWORD") {
				t.Fatal("message content")
			}
		})
	}
}

func smtpFixture(listener net.Listener, security string, cert tls.Certificate, messages chan<- string) error {
	conn, err := listener.Accept()
	if err != nil {
		return err
	}
	defer conn.Close()
	_ = conn.SetDeadline(time.Now().Add(4 * time.Second))
	if security == "tls" {
		conn = tls.Server(conn, &tls.Config{Certificates: []tls.Certificate{cert}, MinVersion: tls.VersionTLS12})
	}
	reader := bufio.NewReader(conn)
	fmt.Fprint(conn, "220 localhost ESMTP\r\n")
	tlsActive := security == "tls"
	for {
		line, err := reader.ReadString('\n')
		if err != nil {
			return err
		}
		switch {
		case strings.HasPrefix(line, "EHLO"):
			if tlsActive {
				fmt.Fprint(conn, "250-localhost\r\n250 AUTH PLAIN\r\n")
			} else {
				fmt.Fprint(conn, "250-localhost\r\n250-STARTTLS\r\n250 AUTH PLAIN\r\n")
			}
		case strings.HasPrefix(line, "STARTTLS"):
			fmt.Fprint(conn, "220 Ready\r\n")
			tlsConn := tls.Server(conn, &tls.Config{Certificates: []tls.Certificate{cert}, MinVersion: tls.VersionTLS12})
			if err := tlsConn.Handshake(); err != nil {
				return err
			}
			conn, reader, tlsActive = tlsConn, bufio.NewReader(tlsConn), true
		case strings.HasPrefix(line, "AUTH PLAIN "):
			if !tlsActive {
				return fmt.Errorf("plaintext auth")
			}
			credentials, err := base64.StdEncoding.DecodeString(strings.TrimSpace(strings.TrimPrefix(line, "AUTH PLAIN ")))
			if err != nil || string(credentials) != "\x00user\x00PASSWORD" {
				return fmt.Errorf("auth content")
			}
			fmt.Fprint(conn, "235 Authenticated\r\n")
		case strings.HasPrefix(line, "MAIL FROM:"), strings.HasPrefix(line, "RCPT TO:"):
			fmt.Fprint(conn, "250 Accepted\r\n")
		case strings.TrimSpace(line) == "DATA":
			fmt.Fprint(conn, "354 Send data\r\n")
			var body strings.Builder
			for {
				line, err := reader.ReadString('\n')
				if err != nil {
					return err
				}
				if line == ".\r\n" {
					break
				}
				body.WriteString(line)
			}
			messages <- body.String()
			fmt.Fprint(conn, "250 Queued\r\n")
		case strings.TrimSpace(line) == "QUIT":
			fmt.Fprint(conn, "221 Bye\r\n")
			return nil
		default:
			return fmt.Errorf("unexpected SMTP command")
		}
	}
}

func TestMailRejectsUntrustedCertificate(t *testing.T) {
	server := httptest.NewTLSServer(nil)
	defer server.Close()
	host, portText, _ := net.SplitHostPort(server.Listener.Addr().String())
	port, _ := strconv.Atoi(portText)
	c := runner.MailConfig{Enabled: true, Host: host, Port: port, Security: "tls", Username: "user", Password: "PASSWORD", From: "from@example.test", To: "to@example.test"}
	if SendMail(context.Background(), c, runner.Event{}) == nil {
		t.Fatal("untrusted TLS certificate accepted")
	}
}
