def start
  Billing::Invoice.create("x")
end

def found
  Billing::Invoice.find("x")
end

def top
  Invoice.create("x")
end

def tools
  Tools.wipe("x")
end

def util
  Util.read("x")
end

# A method of a value: by its name only.
def instance(invoice)
  invoice.save("x")
end

# A method the class does not write itself: nothing says whose.
def missing
  Billing::Invoice.where("x")
end

# A constant the folder does not open: by its name, as before.
def library
  JSON.create("x")
end

# Opened in two files, with the method in both.
def report
  Report.build("x")
end
