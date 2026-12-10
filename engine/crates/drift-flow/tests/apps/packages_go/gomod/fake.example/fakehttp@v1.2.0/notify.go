package fakehttp

import "net/smtp"

// Sender sends something.
type Sender interface {
	Send() error
}

type mailer struct {
	host string
}

func (m mailer) Send() error {
	return smtp.SendMail(m.host, nil, "a", nil, nil)
}

// Notify sends by whatever it is handed.
func Notify(s Sender) error {
	return s.Send()
}
