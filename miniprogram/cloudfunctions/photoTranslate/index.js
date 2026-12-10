const cloud = require('wx-server-sdk');
const { handlePhotoTranslate } = require('./lib/photo');
const { getDefaultFetch } = require('./lib/httpFetch');

cloud.init({
  env: cloud.DYNAMIC_CURRENT_ENV,
});

exports.main = async (event) => handlePhotoTranslate(event || {}, {
  env: process.env,
  fetchImpl: getDefaultFetch(),
  downloadFile: (opts) => cloud.downloadFile(opts),
  deleteFile: (opts) => cloud.deleteFile(opts),
});
