// A line in the system log for what was done.
const { exec } = require('child_process');

module.exports = function (line) {
  exec('logger ' + line);
};
