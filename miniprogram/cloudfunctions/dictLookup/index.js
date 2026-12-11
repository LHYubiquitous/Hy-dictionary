const cloud = require('wx-server-sdk');
const { handleDictLookup } = require('./lib/lookup');
const { getDefaultFetch } = require('./lib/httpFetch');

cloud.init({
  env: cloud.DYNAMIC_CURRENT_ENV,
});

exports.main = async (event) => {
  const db = cloud.database();
  return handleDictLookup(event || {}, {
    db,
    env: process.env,
    fetchImpl: getDefaultFetch(),
  });
};
