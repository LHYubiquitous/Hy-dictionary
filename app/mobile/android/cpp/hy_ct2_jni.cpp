#include <jni.h>
#include <android/log.h>

#include <ctranslate2/translator.h>
#include <sentencepiece_processor.h>

#include <algorithm>
#include <list>
#include <memory>
#include <mutex>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

#define HY_LOG_TAG "HyCt2Engine"
#define HY_LOGE(...) __android_log_print(ANDROID_LOG_ERROR, HY_LOG_TAG, __VA_ARGS__)

namespace {

constexpr size_t kMaxCachedTranslators = 2;

struct LoadedTranslator {
  std::string key;
  std::unique_ptr<ctranslate2::Translator> translator;
  std::unique_ptr<sentencepiece::SentencePieceProcessor> spm;
};

std::mutex g_cache_mutex;
std::list<LoadedTranslator> g_cache_lru;

std::string jbytes_to_string(JNIEnv* env, jbyteArray arr) {
  if (!arr) return {};
  const jsize len = env->GetArrayLength(arr);
  if (len <= 0) return {};
  std::string out(static_cast<size_t>(len), '\0');
  env->GetByteArrayRegion(arr, 0, len, reinterpret_cast<jbyte*>(out.data()));
  return out;
}

jbyteArray string_to_jbytes(JNIEnv* env, const std::string& s) {
  const jsize len = static_cast<jsize>(s.size());
  jbyteArray arr = env->NewByteArray(len);
  if (arr && len > 0) {
    env->SetByteArrayRegion(arr, 0, len, reinterpret_cast<const jbyte*>(s.data()));
  }
  return arr;
}

void throw_runtime_exception(JNIEnv* env, const std::string& msg) {
  jclass ex_cls = env->FindClass("java/lang/RuntimeException");
  if (ex_cls) {
    env->ThrowNew(ex_cls, msg.c_str());
  }
}

LoadedTranslator* get_or_load_locked(const std::string& model_dir,
                                     const std::string& spm_path,
                                     std::string* err_out) {
  const std::string cache_key = model_dir + "|" + spm_path;
  for (auto it = g_cache_lru.begin(); it != g_cache_lru.end(); ++it) {
    if (it->key == cache_key) {
      if (it != g_cache_lru.begin()) {
        g_cache_lru.splice(g_cache_lru.begin(), g_cache_lru, it);
      }
      return &g_cache_lru.front();
    }
  }

  try {
    auto spm = std::make_unique<sentencepiece::SentencePieceProcessor>();
    const auto status = spm->Load(spm_path);
    if (!status.ok()) {
      *err_out = "Failed to load SentencePiece model: " + status.ToString();
      return nullptr;
    }

    ctranslate2::ReplicaPoolConfig pool_config;
    pool_config.num_threads_per_replica = 2;

    auto translator = std::make_unique<ctranslate2::Translator>(
        model_dir,
        ctranslate2::Device::CPU,
        ctranslate2::ComputeType::DEFAULT,
        std::vector<int>{0},
        false,
        pool_config);

    if (g_cache_lru.size() >= kMaxCachedTranslators) {
      g_cache_lru.pop_back();
    }

    LoadedTranslator entry;
    entry.key = cache_key;
    entry.translator = std::move(translator);
    entry.spm = std::move(spm);
    g_cache_lru.push_front(std::move(entry));
    return &g_cache_lru.front();
  } catch (const std::exception& e) {
    *err_out = std::string("Failed to load CTranslate2 model: ") + e.what();
    return nullptr;
  }
}

}  // namespace

extern "C" JNIEXPORT jboolean JNICALL
Java_dev_hy_dictionary_HyCt2Engine_nativeIsAvailable(JNIEnv* /*env*/, jobject /*thiz*/) {
  return JNI_TRUE;
}

extern "C" JNIEXPORT void JNICALL
Java_dev_hy_dictionary_HyCt2Engine_nativeClearCache(JNIEnv* /*env*/, jobject /*thiz*/) {
  std::lock_guard<std::mutex> lock(g_cache_mutex);
  g_cache_lru.clear();
}

extern "C" JNIEXPORT jobjectArray JNICALL
Java_dev_hy_dictionary_HyCt2Engine_nativeTranslateBatch(
    JNIEnv* env,
    jobject /*thiz*/,
    jbyteArray j_model_dir,
    jbyteArray j_spm_path,
    jbyteArray j_target_prefix,
    jobjectArray j_sentences) {
  const std::string model_dir = jbytes_to_string(env, j_model_dir);
  const std::string spm_path = jbytes_to_string(env, j_spm_path);
  const std::string target_prefix = jbytes_to_string(env, j_target_prefix);

  jclass byte_arr_cls = env->FindClass("[B");
  if (!byte_arr_cls) {
    throw_runtime_exception(env, "JNI FindClass [B failed");
    return nullptr;
  }

  const jsize count = j_sentences ? env->GetArrayLength(j_sentences) : 0;
  if (count <= 0) {
    return env->NewObjectArray(0, byte_arr_cls, nullptr);
  }

  std::vector<std::string> inputs;
  inputs.reserve(static_cast<size_t>(count));
  for (jsize i = 0; i < count; ++i) {
    auto item = static_cast<jbyteArray>(env->GetObjectArrayElement(j_sentences, i));
    inputs.push_back(jbytes_to_string(env, item));
    if (item) env->DeleteLocalRef(item);
  }

  std::vector<std::string> outputs;
  outputs.resize(inputs.size());

  try {
    std::lock_guard<std::mutex> lock(g_cache_mutex);
    std::string load_err;
    LoadedTranslator* loaded = get_or_load_locked(model_dir, spm_path, &load_err);
    if (!loaded) {
      HY_LOGE("%s", load_err.c_str());
      throw_runtime_exception(env, load_err);
      return nullptr;
    }

    std::vector<size_t> active_indices;
    std::vector<std::vector<std::string>> batch_tokens;
    active_indices.reserve(inputs.size());
    batch_tokens.reserve(inputs.size());

    for (size_t i = 0; i < inputs.size(); ++i) {
      if (inputs[i].empty()) {
        outputs[i].clear();
        continue;
      }
      std::vector<std::string> pieces;
      const auto enc_status = loaded->spm->Encode(inputs[i], &pieces);
      if (!enc_status.ok()) {
        throw_runtime_exception(env, "SentencePiece encode failed: " + enc_status.ToString());
        return nullptr;
      }
      if (pieces.empty()) {
        outputs[i] = inputs[i];
        continue;
      }
      active_indices.push_back(i);
      batch_tokens.push_back(std::move(pieces));
    }

    if (!batch_tokens.empty()) {
      ctranslate2::TranslationOptions opts;
      opts.beam_size = 3;
      opts.num_hypotheses = 1;
      opts.length_penalty = 0.2f;
      opts.replace_unknowns = true;
      opts.max_decoding_length = 512;

      std::vector<ctranslate2::TranslationResult> results;
      if (!target_prefix.empty()) {
        std::vector<std::vector<std::string>> prefixes(batch_tokens.size(), {target_prefix});
        results = loaded->translator->translate_batch(batch_tokens, prefixes, opts);
      } else {
        results = loaded->translator->translate_batch(batch_tokens, opts);
      }

      for (size_t k = 0; k < results.size() && k < active_indices.size(); ++k) {
        const size_t dst_idx = active_indices[k];
        if (results[k].hypotheses.empty()) {
          outputs[dst_idx].clear();
          continue;
        }
        std::string decoded;
        const auto dec_status = loaded->spm->Decode(results[k].hypotheses[0], &decoded);
        if (!dec_status.ok()) {
          throw_runtime_exception(env, "SentencePiece decode failed: " + dec_status.ToString());
          return nullptr;
        }
        if (!target_prefix.empty() && decoded.rfind(target_prefix, 0) == 0) {
          decoded.erase(0, target_prefix.size());
        }
        // Replace residual SentencePiece word-boundary marker U+2581 ("▁") with ASCII space,
        // matching argostranslate's SentencePieceTokenizer.decode().
        const std::string spm_space = "\xE2\x96\x81";
        size_t pos = 0;
        while ((pos = decoded.find(spm_space, pos)) != std::string::npos) {
          decoded.replace(pos, spm_space.size(), " ");
          pos += 1;
        }
        const size_t first = decoded.find_first_not_of(' ');
        if (first == std::string::npos) {
          decoded.clear();
        } else {
          const size_t last = decoded.find_last_not_of(' ');
          decoded = decoded.substr(first, last - first + 1);
        }
        outputs[dst_idx] = std::move(decoded);
      }
    }
  } catch (const std::exception& e) {
    HY_LOGE("CTranslate2 batch failed: %s", e.what());
    throw_runtime_exception(env, std::string("CTranslate2 translate_batch failed: ") + e.what());
    return nullptr;
  }

  jobjectArray j_out = env->NewObjectArray(count, byte_arr_cls, nullptr);
  if (!j_out) {
    throw_runtime_exception(env, "JNI NewObjectArray failed");
    return nullptr;
  }
  for (jsize i = 0; i < count; ++i) {
    jbyteArray elem = string_to_jbytes(env, outputs[static_cast<size_t>(i)]);
    env->SetObjectArrayElement(j_out, i, elem);
    if (elem) env->DeleteLocalRef(elem);
  }
  return j_out;
}
