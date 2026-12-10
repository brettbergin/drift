import smtplib


def send(message):
    server = smtplib.SMTP("mail.example.test")
    server.send_message(message)
