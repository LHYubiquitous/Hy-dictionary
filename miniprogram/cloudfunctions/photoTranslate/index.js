const cloud = require('wx-server-sdk');
const { handlePhotoTranslate } = require('./lib/photo');

cloud.init({
  env: cloud.DYNAMIC_CURRENT_ENV,
});

exports.main = async (event) => handlePhotoTranslate(event || {}, {
  env: process.env,
  fetchImpl: globalThis.fetch,
  downloadFile: (opts) => cloud.downloadFile(opts),
  deleteFile: (opts) => cloud.deleteFile(opts),
});
