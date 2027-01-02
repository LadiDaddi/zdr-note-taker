# Makes the unencrypted database of an older version, for the upgrade tests.
import sqlite3
import sys

db = sqlite3.connect(sys.argv[1])
db.execute("CREATE TABLE upgrade_test (text)")
db.execute("INSERT INTO upgrade_test VALUES ('purple walrus')")
db.commit()
