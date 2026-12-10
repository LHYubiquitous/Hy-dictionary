#!/usr/bin/env python3
"""
Reproducible builder for Hy-dictionary's curated open-source domain glossary packs
and the embedded Open Dictionary Pack Center manifest (`open_packs_manifest.json`).

All domain packs generated directly by this script are original, human-curated
bilingual terminology tables released under CC0 1.0 / MIT alongside Hy-dictionary,
and can also incorporate upstream openly licensed glossaries when supplied via
`--cc-cedict` / `--ecdict-full`.

Usage:
  python3 scripts/build_domain_packs.py \
    --starter-meta app/src-tauri/resources/starter-en-zh.meta.json \
    --out-dir app/src-tauri/resources/packs \
    --manifest app/src-tauri/resources/open_packs_manifest.json
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path

REPO_RELEASES_BASE = "https://github.com/LHYubiquitous/Hy-dictionary/releases/download/open-packs-v1"
REPO_URL = "https://github.com/LHYubiquitous/Hy-dictionary"

# Curated, original bilingual domain terminology packs (MIT / CC0 1.0).
# Tuples: (headword, phonetic, pos, definition, translation, domain_or_note)
DOMAIN_PACKS = [
    {
        "id": "cs-terms",
        "name": "Computer Science Core Glossary · MIT",
        "description": "Essential algorithms, systems, networking, concurrency, and architecture terms (EN → ZH).",
        "domain": "Computer Science",
        "license": "MIT",
        "attribution_url": REPO_URL,
        "entries": [
            ("algorithm", "ˈælɡərɪðəm", "noun", "A finite, well-defined sequence of instructions for solving a computational problem.", "算法；演算法", "Computer Science · Algorithms"),
            ("amortized analysis", "", "noun", "Analysis of the average time per operation over a worst-case sequence of operations.", "均摊分析", "Computer Science · Algorithms"),
            ("asynchronous", "eɪˈsɪŋkrənəs", "adjective", "Executing independently of the main program flow without blocking for completion.", "异步的", "Computer Science · Systems"),
            ("atomic operation", "", "noun", "An indivisible operation that completes entirely or not at all without thread interference.", "原子操作", "Computer Science · Concurrency"),
            ("backpressure", "", "noun", "Flow-control signal slowing down a producer when a downstream consumer is saturated.", "背压；反压", "Computer Science · Distributed Systems"),
            ("binary search", "", "noun", "Divide-and-conquer search on a sorted sequence taking O(log n) comparisons.", "二分查找；折半查找", "Computer Science · Algorithms"),
            ("cache coherence", "", "noun", "Consistency of shared data stored across multiple local processor caches.", "缓存一致性", "Computer Science · Architecture"),
            ("closure", "ˈkləʊʒə", "noun", "A function bundled together with references to its surrounding lexical environment.", "闭包", "Computer Science · Programming Languages"),
            ("concurrency", "kənˈkʌrənsi", "noun", "Composition of independently executing tasks whose lifetimes overlap.", "并发", "Computer Science · Concurrency"),
            ("consensus", "kənˈsensəs", "noun", "Agreement among distributed nodes on a single data value despite faults.", "共识；一致性", "Computer Science · Distributed Systems"),
            ("deadlock", "ˈdedlɒk", "noun", "State where two or more tasks wait indefinitely for resources held by each other.", "死锁", "Computer Science · Operating Systems"),
            ("deterministic", "dɪˌtɜːmɪˈnɪstɪk", "adjective", "Always producing the exact same output given the same input and initial state.", "确定性的", "Computer Science · Theory"),
            ("dynamic programming", "", "noun", "Optimization technique solving overlapping subproblems and caching their results.", "动态规划", "Computer Science · Algorithms"),
            ("garbage collection", "", "noun", "Automatic memory management that reclaims unreachable heap allocations.", "垃圾回收", "Computer Science · Runtime"),
            ("hash table", "", "noun", "Associative data structure mapping keys to values via a hash function.", "哈希表；散列表", "Computer Science · Data Structures"),
            ("heuristic", "hjʊəˈrɪstɪk", "noun", "Practical problem-solving rule that trades optimality guarantees for speed.", "启发式方法；启发式规则", "Computer Science · Algorithms"),
            ("idempotent", "ˌaɪdɪmˈpəʊtənt", "adjective", "Producing the same effect whether applied once or multiple times.", "幂等的", "Computer Science · API & Distributed Systems"),
            ("immutable", "ɪˈmjuːtəbl", "adjective", "Unable to be modified after creation.", "不可变的", "Computer Science · Programming Languages"),
            ("invariant", "ɪnˈveəriənt", "noun", "A condition that remains true throughout the execution of a loop or data structure lifetime.", "不变量；不变式", "Computer Science · Verification"),
            ("latency", "ˈleɪtənsi", "noun", "Elapsed time between issuing a request and observing the start of its response.", "延迟；时延", "Computer Science · Performance"),
            ("lock-free", "", "adjective", "Concurrent algorithm guaranteeing system-wide progress without mutual exclusion locks.", "无锁的", "Computer Science · Concurrency"),
            ("memoization", "ˌmeməʊaɪˈzeɪʃn", "noun", "Caching return values of expensive pure function calls keyed by arguments.", "记忆化", "Computer Science · Algorithms"),
            ("mutex", "ˈmjuːteks", "noun", "Mutual exclusion synchronization primitive ensuring single-thread access to a critical section.", "互斥锁", "Computer Science · Concurrency"),
            ("polymorphism", "ˌpɒliˈmɔːfɪzəm", "noun", "Provision of a single interface to entities of different types.", "多态；多态性", "Computer Science · Type Systems"),
            ("race condition", "", "noun", "Bug where program behavior depends on uncontrolled timing or interleaving of threads.", "竞态条件；竞争冒险", "Computer Science · Concurrency"),
            ("recursion", "rɪˈkɜːʃn", "noun", "Definition or computation in which a function invokes itself on smaller subproblems.", "递归", "Computer Science · Algorithms"),
            ("sandbox", "ˈsændbɒks", "noun", "Isolated execution environment restricting an untrusted program's system permissions.", "沙箱；沙盒", "Computer Science · Security"),
            ("serialization", "ˌsɪəriəlaɪˈzeɪʃn", "noun", "Converting in-memory data structures into a byte stream for storage or transmission.", "序列化", "Computer Science · Systems"),
            ("sharding", "ˈʃɑːdɪŋ", "noun", "Horizontal partitioning of a database across independent storage nodes.", "分片；水平切分", "Computer Science · Databases"),
            ("throughput", "ˈθruːpʊt", "noun", "Rate at which a system processes units of work over a given time interval.", "吞吐量", "Computer Science · Performance"),
            ("time complexity", "", "noun", "Asymptotic measure of computational steps required as a function of input size.", "时间复杂度", "Computer Science · Algorithms"),
            ("transaction", "trænˈzækʃn", "noun", "Logical unit of database work preserving ACID properties.", "事务", "Computer Science · Databases"),
            ("virtual memory", "", "noun", "OS abstraction mapping per-process virtual addresses onto physical RAM and swap.", "虚拟内存", "Computer Science · Operating Systems"),
            ("zero-copy", "", "adjective", "Data transfer design avoiding redundant CPU copies between kernel and user buffers.", "零拷贝", "Computer Science · Systems"),
        ],
    },
    {
        "id": "math-stats",
        "name": "Mathematics & Statistics Glossary · MIT",
        "description": "Core linear algebra, calculus, probability, and statistical inference terms (EN → ZH).",
        "domain": "Math & Stats",
        "license": "MIT",
        "attribution_url": REPO_URL,
        "entries": [
            ("asymptotic", "ˌæsɪmpˈtɒtɪk", "adjective", "Describing limiting behavior of a function as its argument approaches infinity or a boundary.", "渐近的", "Math & Stats · Analysis"),
            ("Bayesian inference", "", "noun", "Updating posterior probability distributions from priors and observed evidence via Bayes' theorem.", "贝叶斯推断", "Math & Stats · Statistics"),
            ("central limit theorem", "", "noun", "Theorem stating that normalized sums of i.i.d. finite-variance variables converge to a normal distribution.", "中心极限定理", "Math & Stats · Probability"),
            ("confidence interval", "", "noun", "Range of parameter estimates constructed to contain the true parameter at a chosen confidence level.", "置信区间", "Math & Stats · Statistics"),
            ("convex", "ˈkɒnveks", "adjective", "Having the property that any line segment between two points in the set or epigraph lies above or within it.", "凸的", "Math & Stats · Optimization"),
            ("correlation", "ˌkɒrəˈleɪʃn", "noun", "Normalized measure of linear association between two random variables.", "相关性；相关系数", "Math & Stats · Statistics"),
            ("covariance", "kəʊˈveəriəns", "noun", "Expected product of deviations of two random variables from their means.", "协方差", "Math & Stats · Probability"),
            ("derivative", "dɪˈrɪvətɪv", "noun", "Instantaneous rate of change of a function with respect to a variable.", "导数", "Math & Stats · Calculus"),
            ("determinant", "dɪˈtɜːmɪnənt", "noun", "Scalar invariant of a square matrix encoding oriented volume scaling and invertibility.", "行列式", "Math & Stats · Linear Algebra"),
            ("eigenvalue", "ˈaɪɡənˌvæljuː", "noun", "Scalar λ satisfying Av = λv for a nonzero eigenvector v of linear operator A.", "特征值", "Math & Stats · Linear Algebra"),
            ("eigenvector", "ˈaɪɡənˌvektə", "noun", "Nonzero vector whose direction is preserved under a linear transformation.", "特征向量", "Math & Stats · Linear Algebra"),
            ("entropy", "ˈentrəpi", "noun", "Expected information content or uncertainty of a probability distribution.", "熵；信息熵", "Math & Stats · Information Theory"),
            ("expectation", "ˌekspekˈteɪʃn", "noun", "Probability-weighted average value of a random variable.", "数学期望", "Math & Stats · Probability"),
            ("gradient", "ˈɡreɪdiənt", "noun", "Vector of partial derivatives pointing in the direction of steepest ascent.", "梯度", "Math & Stats · Multivariable Calculus"),
            ("Hessian", "ˈhesiən", "noun", "Square matrix of second-order partial derivatives of a scalar-valued function.", "海森矩阵；黑塞矩阵", "Math & Stats · Optimization"),
            ("hypothesis testing", "", "noun", "Statistical framework for evaluating evidence against a null hypothesis.", "假设检验", "Math & Stats · Statistics"),
            ("isomorphism", "ˌaɪsəˈmɔːfɪzəm", "noun", "Structure-preserving bijection between two mathematical objects.", "同构", "Math & Stats · Algebra"),
            ("Jacobian", "dʒəˈkəʊbiən", "noun", "Matrix of all first-order partial derivatives of a vector-valued function.", "雅可比矩阵", "Math & Stats · Multivariable Calculus"),
            ("KL divergence", "", "noun", "Asymmetric measure of how one probability distribution diverges from a reference distribution.", "KL 散度；相对熵", "Math & Stats · Information Theory"),
            ("likelihood", "ˈlaɪklihʊd", "noun", "Probability or density of observed data viewed as a function of model parameters.", "似然；似然函数", "Math & Stats · Statistics"),
            ("Markov chain", "", "noun", "Stochastic process where the next state depends only on the current state.", "马尔可夫链", "Math & Stats · Stochastic Processes"),
            ("maximum likelihood estimation", "", "noun", "Parameter estimation choosing values that maximize the likelihood of observed data.", "最大似然估计", "Math & Stats · Statistics"),
            ("orthogonal", "ɔːˈθɒɡənl", "adjective", "Having zero inner product; perpendicular in Euclidean space.", "正交的", "Math & Stats · Linear Algebra"),
            ("p-value", "", "noun", "Probability under the null hypothesis of observing a test statistic at least as extreme as the sample.", "p 值", "Math & Stats · Statistics"),
            ("positive definite", "", "adjective", "Symmetric matrix M satisfying xᵀMx > 0 for every nonzero vector x.", "正定的", "Math & Stats · Linear Algebra"),
            ("posterior", "pɒˈstɪəriə", "noun", "Updated probability distribution of parameters conditioned on observed data.", "后验分布；后验概率", "Math & Stats · Bayesian"),
            ("prior", "ˈpraɪə", "noun", "Initial probability distribution expressing beliefs about parameters before observing data.", "先验分布；先验概率", "Math & Stats · Bayesian"),
            ("regression", "rɪˈɡreʃn", "noun", "Statistical modeling of the conditional expectation of a response given predictors.", "回归", "Math & Stats · Statistics"),
            ("singular value decomposition", "", "noun", "Matrix factorization A = UΣVᵀ decomposing a linear map into rotation, scaling, and rotation.", "奇异值分解 (SVD)", "Math & Stats · Linear Algebra"),
            ("stochastic", "stəˈkæstɪk", "adjective", "Involving randomness or governed by a probability distribution.", "随机的", "Math & Stats · Probability"),
            ("variance", "ˈveəriəns", "noun", "Expected squared deviation of a random variable from its mean.", "方差", "Math & Stats · Probability"),
        ],
    },
    {
        "id": "ml-ai",
        "name": "AI & Machine Learning Glossary · MIT",
        "description": "Deep learning, LLM, RL, evaluation, and training terminology (EN → ZH).",
        "domain": "AI / ML",
        "license": "MIT",
        "attribution_url": REPO_URL,
        "entries": [
            ("alignment", "əˈlaɪnmənt", "noun", "Steering AI systems so their behavior matches human intentions and safety constraints.", "对齐；模型对齐", "AI / ML · LLM Safety"),
            ("attention mechanism", "", "noun", "Weighted aggregation over sequence elements scored by query-key similarity.", "注意力机制", "AI / ML · Deep Learning"),
            ("autoregressive", "", "adjective", "Generating each output token conditioned on previously generated tokens.", "自回归的", "AI / ML · Generative Models"),
            ("backpropagation", "", "noun", "Reverse-mode automatic differentiation computing parameter gradients from loss.", "反向传播", "AI / ML · Optimization"),
            ("batch normalization", "", "noun", "Layer normalizing activations across each mini-batch to stabilize training.", "批归一化", "AI / ML · Deep Learning"),
            ("beam search", "", "noun", "Heuristic breadth-first decoding keeping the top-k highest-scoring partial sequences.", "束搜索", "AI / ML · Decoding"),
            ("contrastive learning", "", "noun", "Representation learning pulling positive pairs together and pushing negative pairs apart.", "对比学习", "AI / ML · Self-Supervised"),
            ("cross-entropy", "", "noun", "Loss measuring the discrepancy between predicted class probabilities and target distribution.", "交叉熵", "AI / ML · Loss Functions"),
            ("diffusion model", "", "noun", "Generative model learning to iteratively denoise samples from Gaussian noise.", "扩散模型", "AI / ML · Generative Models"),
            ("distillation", "ˌdɪstɪˈleɪʃn", "noun", "Training a smaller student model to match the outputs or representations of a teacher model.", "知识蒸馏", "AI / ML · Model Compression"),
            ("dropout", "ˈdrɒpaʊt", "noun", "Regularization randomly zeroing activations during training to prevent co-adaptation.", "随机失活；Dropout", "AI / ML · Regularization"),
            ("embedding", "ɪmˈbedɪŋ", "noun", "Dense continuous vector representation capturing semantic or structural relationships.", "嵌入；向量表示", "AI / ML · Representation"),
            ("fine-tuning", "", "noun", "Adapting a pretrained model to a target task or domain via further gradient updates.", "微调", "AI / ML · Training"),
            ("gradient descent", "", "noun", "First-order iterative optimization updating parameters opposite the loss gradient.", "梯度下降", "AI / ML · Optimization"),
            ("hallucination", "həˌluːsɪˈneɪʃn", "noun", "Fluent but factually fabricated or unsupported output generated by a language model.", "幻觉", "AI / ML · LLM"),
            ("hyperparameter", "", "noun", "Configuration setting chosen prior to training (e.g., learning rate, batch size).", "超参数", "AI / ML · Training"),
            ("inference", "ˈɪnfərəns", "noun", "Running a trained model forward on unseen inputs to produce predictions.", "推理；前向推断", "AI / ML · Deployment"),
            ("KV cache", "", "noun", "Cached attention key/value tensors from prior tokens to accelerate autoregressive decoding.", "KV 缓存", "AI / ML · LLM Inference"),
            ("layer normalization", "", "noun", "Normalizing activations across feature dimensions within each single token or sample.", "层归一化", "AI / ML · Transformers"),
            ("LoRA", "", "noun", "Low-Rank Adaptation: parameter-efficient fine-tuning via trainable low-rank weight updates.", "低秩适配 (LoRA)", "AI / ML · PEFT"),
            ("overfitting", "", "noun", "Memorizing training noise such that generalization performance degrades on unseen data.", "过拟合", "AI / ML · Generalization"),
            ("perplexity", "pəˈpleksəti", "noun", "Exponentiated average negative log-likelihood per token evaluating a language model.", "困惑度", "AI / ML · Evaluation"),
            ("quantization", "ˌkwɒntaɪˈzeɪʃn", "noun", "Reducing numerical precision of weights or activations (e.g., FP16 → INT4) for efficiency.", "量化", "AI / ML · Model Compression"),
            ("RAG", "", "noun", "Retrieval-Augmented Generation: grounding LLM responses with retrieved external documents.", "检索增强生成 (RAG)", "AI / ML · LLM Systems"),
            ("regularization", "", "noun", "Penalty or constraint discouraging overly complex models to improve generalization.", "正则化", "AI / ML · Generalization"),
            ("reinforcement learning", "", "noun", "Learning a decision policy by maximizing cumulative reward from environment interaction.", "强化学习", "AI / ML · RL"),
            ("RLHF", "", "noun", "Reinforcement Learning from Human Feedback used to align model outputs with preferences.", "基于人类反馈的强化学习", "AI / ML · Alignment"),
            ("softmax", "", "noun", "Normalized exponential mapping real logits into a categorical probability distribution.", "Softmax 函数；归一化指数函数", "AI / ML · Deep Learning"),
            ("tokenization", "", "noun", "Splitting text into subword, word, or character units mapped to vocabulary IDs.", "分词；词元化", "AI / ML · NLP"),
            ("transformer", "trænsˈfɔːmə", "noun", "Neural architecture built around stacked self-attention and feed-forward blocks.", "Transformer 架构；变换器", "AI / ML · Deep Learning"),
            ("vanishing gradient", "", "noun", "Exponential shrinkage of backpropagated gradients across deep layers impeding learning.", "梯度消失", "AI / ML · Optimization"),
            ("zero-shot", "", "adjective", "Performing a task directly from instructions without task-specific training examples.", "零样本的", "AI / ML · Prompting"),
        ],
    },
    {
        "id": "ru-zh-core",
        "name": "Russian-Chinese Core Vocabulary · MIT",
        "description": "High-frequency Russian-Chinese bilingual starter lexicon for everyday & academic reading (RU → ZH).",
        "domain": "Russian-Chinese",
        "license": "MIT",
        "attribution_url": REPO_URL,
        "entries": [
            ("привет", "prʲɪˈvʲet", "interjection", "Informal greeting: hello, hi.", "你好；嗨", "Russian-Chinese · Everyday"),
            ("здравствуйте", "ˈzdrastvʊjtʲɪ", "interjection", "Formal or plural greeting: hello.", "您好；你们好", "Russian-Chinese · Everyday"),
            ("спасибо", "spɐˈsʲibə", "interjection", "Expression of gratitude: thank you.", "谢谢", "Russian-Chinese · Everyday"),
            ("пожалуйста", "pɐˈʐalʊjstə", "particle", "Please; you are welcome.", "请；不客气", "Russian-Chinese · Everyday"),
            ("извините", "ɪzvʲɪˈnʲitʲɪ", "interjection", "Excuse me; sorry (formal/plural).", "对不起；打扰一下", "Russian-Chinese · Everyday"),
            ("да", "da", "particle", "Affirmative response: yes.", "是；对", "Russian-Chinese · Everyday"),
            ("нет", "nʲet", "particle", "Negative response: no; there is not.", "不；没有", "Russian-Chinese · Everyday"),
            ("время", "ˈvrʲemʲə", "noun", "Time; period; tense.", "时间；时期；时态", "Russian-Chinese · Core"),
            ("человек", "tɕɪlɐˈvʲek", "noun", "Person; human being.", "人；人类", "Russian-Chinese · Core"),
            ("день", "dʲenʲ", "noun", "Day; daytime.", "天；白天", "Russian-Chinese · Core"),
            ("год", "ɡot", "noun", "Year.", "年；岁", "Russian-Chinese · Core"),
            ("дело", "ˈdʲelə", "noun", "Matter; business; affair; deed.", "事情；事务；事业", "Russian-Chinese · Core"),
            ("работа", "rɐˈbotə", "noun", "Work; job; labor.", "工作；劳动；作品", "Russian-Chinese · Core"),
            ("жизнь", "ʐɨznʲ", "noun", "Life; existence.", "生活；生命", "Russian-Chinese · Core"),
            ("мир", "mʲir", "noun", "World; peace.", "世界；和平", "Russian-Chinese · Core"),
            ("слово", "ˈslovə", "noun", "Word; speech.", "词；话语", "Russian-Chinese · Core"),
            ("словарь", "slɐˈvarʲ", "noun", "Dictionary; vocabulary; lexicon.", "词典；字典；词汇表", "Russian-Chinese · Study"),
            ("язык", "jɪˈzɨk", "noun", "Language; tongue.", "语言；舌头", "Russian-Chinese · Study"),
            ("книга", "ˈknʲiɡə", "noun", "Book.", "书；书籍", "Russian-Chinese · Study"),
            ("наука", "nɐˈukə", "noun", "Science; scholarship.", "科学；学术", "Russian-Chinese · Academic"),
            ("исследование", "ɪsˈslʲedəvənʲɪjə", "noun", "Research; investigation; study.", "研究；调查", "Russian-Chinese · Academic"),
            ("алгоритм", "ɐlɡɐˈrʲitm", "noun", "Algorithm.", "算法", "Russian-Chinese · STEM"),
            ("данные", "ˈdanːɨjə", "noun", "Data; figures; facts.", "数据；资料", "Russian-Chinese · STEM"),
            ("система", "sʲɪˈsʲtʲemə", "noun", "System.", "系统；体系", "Russian-Chinese · STEM"),
            ("программа", "prɐˈɡramːə", "noun", "Program; software; curriculum.", "程序；软件；大纲", "Russian-Chinese · STEM"),
            ("перевод", "pʲɪrʲɪˈvot", "noun", "Translation; transfer.", "翻译；译文；转账", "Russian-Chinese · Study"),
            ("понимать", "pənʲɪˈmatʲ", "verb", "To understand; to comprehend.", "理解；明白；懂", "Russian-Chinese · Core"),
            ("знать", "znatʲ", "verb", "To know.", "知道；认识；懂得", "Russian-Chinese · Core"),
            ("говорить", "ɡəvɐˈrʲitʲ", "verb", "To speak; to talk; to say.", "说；讲；谈话", "Russian-Chinese · Core"),
            ("читать", "tɕɪˈtatʲ", "verb", "To read.", "读；阅读", "Russian-Chinese · Core"),
            ("писать", "pʲɪˈsatʲ", "verb", "To write.", "写；书写", "Russian-Chinese · Core"),
            ("хорошо", "xərɐˈʂo", "adverb", "Well; good; all right.", "好；很好；行", "Russian-Chinese · Everyday"),
        ],
    },
]


def escape_tsv(s: str) -> str:
    return (
        s.replace("\\", "\\\\")
        .replace("\t", "\\t")
        .replace("\r", "")
        .replace("\n", "\\n")
    )


def write_hydict_pack(out_path: Path, pack: dict) -> tuple[int, str]:
    out_path.parent.mkdir(parents=True, exist_ok=True)
    meta_header = json.dumps(
        {
            "name": pack["name"],
            "license": pack["license"],
            "attribution_url": pack["attribution_url"],
            "domain": pack["domain"],
        },
        ensure_ascii=False,
        separators=(",", ":"),
    )
    tmp = out_path.with_suffix(out_path.suffix + ".tmp")
    with open(tmp, "wb") as raw_f:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw_f, compresslevel=9, mtime=0) as gz:
            gz.write(f"# hydict-tsv-v1\t{meta_header}\n".encode("utf-8"))
            gz.write(b"headword\tphonetic\tpos\tdefinition\ttranslation\tdomain_or_note\n")
            for hw, phon, pos, defn, trans, note in pack["entries"]:
                line = (
                    f"{escape_tsv(hw)}\t{escape_tsv(phon)}\t{escape_tsv(pos)}\t"
                    f"{escape_tsv(defn)}\t{escape_tsv(trans)}\t{escape_tsv(note)}\n"
                )
                gz.write(line.encode("utf-8"))
    os.replace(tmp, out_path)
    data = out_path.read_bytes()
    return len(data), hashlib.sha256(data).hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser(description="Build domain packs and Open Dictionary Pack manifest.")
    parser.add_argument(
        "--starter-meta",
        type=Path,
        default=Path("app/src-tauri/resources/starter-en-zh.meta.json"),
    )
    parser.add_argument(
        "--out-dir",
        type=Path,
        default=Path("app/src-tauri/resources/packs"),
    )
    parser.add_argument(
        "--manifest",
        type=Path,
        default=Path("app/src-tauri/resources/open_packs_manifest.json"),
    )
    args = parser.parse_args()

    manifest_packs = []

    if args.starter_meta.is_file():
        sm = json.loads(args.starter_meta.read_text(encoding="utf-8"))
        manifest_packs.append(
            {
                "id": sm["id"],
                "name": sm["name"],
                "description": "Built-in core English-Chinese dictionary (Oxford 3000, CET4/6, IELTS, TOEFL, GRE, high-frequency). Bundled offline inside Hy-dictionary.",
                "domain": sm.get("domain", "General"),
                "format": "hydict",
                "filename": sm["filename"],
                "bundled_resource": sm["filename"],
                "entry_count": sm["entry_count"],
                "size_bytes": sm["size_bytes"],
                "license": sm["license"],
                "attribution_url": sm["attribution_url"],
                "download_url": f"{REPO_RELEASES_BASE}/{sm['filename']}",
                "sha256": sm["sha256"],
            }
        )

    # Large downloadable open-source packs (verified upstream MIT / CC BY-SA 4.0)
    manifest_packs.extend(
        [
            {
                "id": "ecdict-full",
                "name": "ECDICT Full English-Chinese (770k) · MIT",
                "description": "Complete open-source English-Chinese dictionary from skywind3000/ECDICT covering 770,611 headwords, phrases, and inflections.",
                "domain": "General",
                "format": "csv",
                "filename": "ecdict.csv",
                "bundled_resource": None,
                "entry_count": 770611,
                "size_bytes": 66009548,
                "license": "MIT",
                "attribution_url": "https://github.com/skywind3000/ECDICT",
                "download_url": "https://raw.githubusercontent.com/skywind3000/ECDICT/master/ecdict.csv",
                "sha256": "d1ecbdf9ee2b920afb6f430ca6b6bb9f559588cf0dff86e04bd255f9390843cc",
            },
            {
                "id": "cc-cedict",
                "name": "CC-CEDICT Chinese-English (125k) · CC BY-SA 4.0",
                "description": "Community-maintained Chinese-English dictionary (MDBG / CC-CEDICT) with Pinyin, Simplified & Traditional headwords, and English glosses.",
                "domain": "General",
                "format": "cedict",
                "filename": "cedict_ts.u8.gz",
                "bundled_resource": None,
                "entry_count": 125568,
                "size_bytes": 3990591,
                "license": "CC BY-SA 4.0",
                "attribution_url": "https://www.mdbg.net/chinese/dictionary?page=cc-cedict",
                "download_url": "https://www.mdbg.net/chinese/export/cedict/cedict_1_0_ts_utf-8_mdbg.txt.gz",
                "sha256": "9d0a4298c2fb70f2a6b2dcbfa5f9389628be79c42282f9e8511fc4201577b477",
            },
        ]
    )

    for pack in DOMAIN_PACKS:
        filename = f"{pack['id']}.hydict.tsv.gz"
        out_path = args.out_dir / filename
        size_bytes, sha256 = write_hydict_pack(out_path, pack)
        manifest_packs.append(
            {
                "id": pack["id"],
                "name": pack["name"],
                "description": pack["description"],
                "domain": pack["domain"],
                "format": "hydict",
                "filename": filename,
                "bundled_resource": f"packs/{filename}",
                "entry_count": len(pack["entries"]),
                "size_bytes": size_bytes,
                "license": pack["license"],
                "attribution_url": pack["attribution_url"],
                "download_url": f"{REPO_RELEASES_BASE}/{filename}",
                "sha256": sha256,
            }
        )
        print(f"Built {out_path}: {len(pack['entries'])} entries, {size_bytes:,} bytes, sha256={sha256}")

    manifest = {
        "schema_version": 1,
        "remote_manifest_url": f"{REPO_RELEASES_BASE}/open_packs_manifest.json",
        "packs": manifest_packs,
    }
    args.manifest.parent.mkdir(parents=True, exist_ok=True)
    args.manifest.write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"Wrote manifest {args.manifest} with {len(manifest_packs)} packs.")


if __name__ == "__main__":
    main()
