const yamlish = require('yamlish');

exports.parse = function parse(text) {
  return yamlish.load(text);
};
