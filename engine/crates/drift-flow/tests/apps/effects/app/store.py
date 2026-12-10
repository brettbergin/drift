class Store:
    def open(self, path):
        return path

    def load(self, path):
        self.open(path)
        return open(path).read()
