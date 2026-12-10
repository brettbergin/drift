import os

import envpkg

envpkg.render("a")
envpkg.run("b")
envpkg.token()
envpkg.secret()
envpkg.Settings()
home = os.environ["APP_HOME"]
