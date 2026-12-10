const cloud = require('wx-server-sdk');
const { handleTranslateText } = require('./lib/translator');
const { getDefaultFetch } = require('./lib/httpFetch');

cloud.init({
  env: cloud.DYNAMIC_CURRENT_ENV,
});

exports.main = async (event) => handleTranslateText(event || {}, {
  env: process.env,
  fetchImpl: getDefaultFetch(),
});
