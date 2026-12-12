#!/usr/bin/env python3
"""
Reproducible builder for Hy-dictionary's open-source domain dictionary packs
and the embedded Open Dictionary Pack Center manifest (`open_packs_manifest.json`).

Sources (all explicitly licensed and audited in `LICENSE_AUDIT.md`):
- Curated modern terminology seeds (CS, Math & Stats, AI / ML, Russian-Chinese) — MIT
- Domain-tagged entries (`[计]`, `[数]`, `[统]`, `[医]`, `[经]`, `[法]`) extracted
  from official `skywind3000/ECDICT` (`ecdict.csv`) — MIT License

Usage:
  python3 scripts/build_domain_packs.py \
    --ecdict .tools/scratch/ecdict/ecdict.csv \
    --starter-meta app/src-tauri/resources/starter-en-zh.meta.json \
    --out-dir app/src-tauri/resources/packs \
    --manifest app/src-tauri/resources/open_packs_manifest.json
"""

from __future__ import annotations

import argparse
import csv
import gzip
import hashlib
import json
import os
import re
from pathlib import Path

REPO_RELEASES_BASE = "https://github.com/LHYubiquitous/Hy-dictionary/releases/download/open-packs-v1"
REPO_URL = "https://github.com/LHYubiquitous/Hy-dictionary"
ECDICT_URL = "https://github.com/skywind3000/ECDICT"

# Curated, original bilingual domain terminology seeds (MIT).
# Tuples: (headword, phonetic, pos, definition, translation, domain_or_note)
CURATED_PACKS = [
    {
        "id": "cs-terms",
        "name": "Computer Science Core · MIT",
        "description": "High-frequency algorithms, operating systems, networking, databases, and programming terms (EN → ZH).",
        "domain": "Computer Science",
        "license": "MIT",
        "attribution_url": ECDICT_URL,
        "ecdict_tags": ["[计]"],
        "ecdict_limit": 4000,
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
        "name": "Mathematics & Statistics · MIT",
        "description": "Linear algebra, calculus, probability, optimization, and statistical inference terms (EN → ZH).",
        "domain": "Math & Stats",
        "license": "MIT",
        "attribution_url": ECDICT_URL,
        "ecdict_tags": ["[数]", "[统]"],
        "ecdict_def_regex": r"\((?:mathematics|statistics|geometry|algebra|calculus|trigonometry|probability)\)",
        "ecdict_limit": 2000,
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
        "name": "AI & Machine Learning · MIT",
        "description": "Deep learning, LLM, RL, evaluation, optimization, and neural network terminology (EN → ZH).",
        "domain": "AI / ML",
        "license": "MIT",
        "attribution_url": ECDICT_URL,
        "ecdict_tags": [],
        "ecdict_word_regex": r"^(?:neural|machine learning|deep learning|artificial intelligence|reinforcement learning|supervised learning|unsupervised learning|semi-supervised|self-supervised|backpropagat|hyperparameter|overfit|underfit|tokenizer|tokenization|autoencoder|perceptron|convolutional|monte carlo|bayesian|markov|support vector|decision tree|random forest|principal component|cross-entropy|q-learning|softmax|sigmoid|k-means|naive bayes|gradient boosting|natural language processing|computer vision|speech recognition|linear regression|logistic regression|gradient descent|neural network|recurrent neural|convolutional neural|generative adversarial|language model|large language|knowledge distillation|transfer learning|meta-learning|federated learning|contrastive learning|attention mechanism|beam search|word embedding|dimensionality reduction|feature extraction|feature engineering|confusion matrix|roc curve|auc|f1 score|regularization|stochastic gradient|batch normalization|layer normalization|activation function|loss function|objective function|cost function|hidden layer|pooling layer|dropout|early stopping|cross-validation|hyperplane|eigenvalue|eigenvector)",
        "ecdict_limit": 500,
        "entries": [
            ("activation function", "", "noun", "Non-linear function applied to a neuron's weighted sum so neural networks can model complex mappings.", "激活函数", "AI / ML · Deep Learning"),
            ("agent", "ˈeɪdʒənt", "noun", "Autonomous AI system that perceives context, plans, invokes tools, and takes actions toward a goal.", "智能体；AI 代理", "AI / ML · Agents"),
            ("alignment", "əˈlaɪnmənt", "noun", "Steering AI systems so their behavior matches human intentions and safety constraints.", "对齐；模型对齐", "AI / ML · LLM Safety"),
            ("attention mechanism", "", "noun", "Weighted aggregation over sequence elements scored by query-key similarity.", "注意力机制", "AI / ML · Deep Learning"),
            ("autoencoder", "", "noun", "Neural network trained to compress inputs into a latent code and reconstruct them.", "自编码器", "AI / ML · Representation"),
            ("autoregressive", "", "adjective", "Generating each output token conditioned on previously generated tokens.", "自回归的", "AI / ML · Generative Models"),
            ("backpropagation", "", "noun", "Reverse-mode automatic differentiation computing parameter gradients from loss.", "反向传播", "AI / ML · Optimization"),
            ("batch", "bætʃ", "noun", "Subset of training examples processed together in one forward and backward pass.", "批次；批处理样本", "AI / ML · Training"),
            ("batch normalization", "", "noun", "Layer normalizing activations across each mini-batch to stabilize training.", "批归一化", "AI / ML · Deep Learning"),
            ("beam search", "", "noun", "Heuristic breadth-first decoding keeping the top-k highest-scoring partial sequences.", "束搜索", "AI / ML · Decoding"),
            ("benchmark", "ˈbentʃmɑːk", "noun", "Standardized dataset and metric suite used to evaluate and compare model performance.", "基准测试；评测集", "AI / ML · Evaluation"),
            ("bias", "ˈbaɪəs", "noun", "Learnable offset parameter in a layer, or systematic prediction error / skew in model outputs.", "偏置；偏差", "AI / ML · Statistics & Safety"),
            ("catastrophic forgetting", "", "noun", "Tendency of a neural network to lose previously learned capabilities when trained on new tasks.", "灾难性遗忘", "AI / ML · Continual Learning"),
            ("chain-of-thought", "", "noun", "Prompting or training technique that elicits step-by-step intermediate reasoning before the final answer.", "思维链 (CoT)", "AI / ML · Reasoning"),
            ("classifier", "ˈklæsɪfaɪə", "noun", "Model that assigns discrete class labels to input instances.", "分类器", "AI / ML · Supervised Learning"),
            ("clustering", "ˈklʌstərɪŋ", "noun", "Unsupervised grouping of data points by similarity without ground-truth labels.", "聚类", "AI / ML · Unsupervised Learning"),
            ("context window", "", "noun", "Maximum number of input and output tokens a language model can attend to at once.", "上下文窗口", "AI / ML · LLM"),
            ("contrastive learning", "", "noun", "Representation learning pulling positive pairs together and pushing negative pairs apart.", "对比学习", "AI / ML · Self-Supervised"),
            ("convolutional", "", "adjective", "Using local sliding filter kernels to extract translation-equivariant spatial or temporal features.", "卷积的", "AI / ML · Deep Learning"),
            ("cosine similarity", "", "noun", "Cosine of the angle between two embedding vectors measuring directional semantic similarity.", "余弦相似度", "AI / ML · Representation"),
            ("cross-entropy", "", "noun", "Loss measuring the discrepancy between predicted class probabilities and target distribution.", "交叉熵", "AI / ML · Loss Functions"),
            ("data augmentation", "", "noun", "Applying label-preserving transformations to expand training data diversity.", "数据增强", "AI / ML · Training"),
            ("decoder", "dɪˈkəʊdə", "noun", "Model component generating output tokens or reconstructions from latent or contextual states.", "解码器", "AI / ML · Architecture"),
            ("diffusion model", "", "noun", "Generative model learning to iteratively denoise samples from Gaussian noise.", "扩散模型", "AI / ML · Generative Models"),
            ("dimension", "daɪˈmenʃn", "noun", "Number of coordinates or features in a vector space or tensor axis.", "维度", "AI / ML · Representation"),
            ("distillation", "ˌdɪstɪˈleɪʃn", "noun", "Training a smaller student model to match the outputs or representations of a teacher model.", "知识蒸馏", "AI / ML · Model Compression"),
            ("dropout", "ˈdrɒpaʊt", "noun", "Regularization randomly zeroing activations during training to prevent co-adaptation.", "随机失活；Dropout", "AI / ML · Regularization"),
            ("embedding", "ɪmˈbedɪŋ", "noun", "Dense continuous vector representation capturing semantic or structural relationships.", "嵌入；向量表示", "AI / ML · Representation"),
            ("encoder", "ɪnˈkəʊdə", "noun", "Model component mapping raw input tokens, pixels, or audio into dense hidden representations.", "编码器", "AI / ML · Architecture"),
            ("ensemble", "ɒnˈsɒmbl", "noun", "Combining predictions from multiple models to reduce variance or improve accuracy.", "集成学习；模型集成", "AI / ML · Modeling"),
            ("epoch", "ˈiːpɒk", "noun", "One complete pass through the entire training dataset.", "训练轮次；Epoch", "AI / ML · Training"),
            ("feature", "ˈfiːtʃə", "noun", "Individual measurable input attribute or learned intermediate representation of data.", "特征", "AI / ML · Modeling"),
            ("federated learning", "", "noun", "Decentralized training across client devices without centralizing raw private data.", "联邦学习", "AI / ML · Privacy"),
            ("few-shot", "", "adjective", "Adapting a model to a task using only a handful of demonstration examples in the prompt.", "少样本的", "AI / ML · Prompting"),
            ("fine-tuning", "", "noun", "Adapting a pretrained model to a target task or domain via further gradient updates.", "微调", "AI / ML · Training"),
            ("flash attention", "", "noun", "IO-aware exact attention algorithm tiling Q/K/V blocks in SRAM to cut HBM traffic and memory.", "FlashAttention 高效注意力", "AI / ML · Systems"),
            ("function calling", "", "noun", "Structured interface allowing an LLM to emit typed tool invocations and consume their results.", "函数调用；工具调用", "AI / ML · Agents"),
            ("gradient descent", "", "noun", "First-order iterative optimization updating parameters opposite the loss gradient.", "梯度下降", "AI / ML · Optimization"),
            ("guardrail", "", "noun", "Policy filter or verifier constraining model inputs and outputs for safety and compliance.", "安全护栏", "AI / ML · LLM Safety"),
            ("hallucination", "həˌluːsɪˈneɪʃn", "noun", "Fluent but factually fabricated or unsupported output generated by a language model.", "幻觉", "AI / ML · LLM"),
            ("hyperparameter", "", "noun", "Configuration setting chosen prior to training (e.g., learning rate, batch size).", "超参数", "AI / ML · Training"),
            ("in-context learning", "", "noun", "Ability of an LLM to infer a task from examples in the prompt without updating weights.", "上下文学习 (ICL)", "AI / ML · LLM"),
            ("inference", "ˈɪnfərəns", "noun", "Running a trained model forward on unseen inputs to produce predictions.", "推理；前向推断", "AI / ML · Deployment"),
            ("interpretability", "", "noun", "Degree to which a model's internal representations and decisions can be understood by humans.", "可解释性", "AI / ML · Safety"),
            ("kernel", "ˈkɜːnl", "noun", "Positive-definite similarity function (kernel trick) or small learnable filter in a CNN / GPU compute kernel.", "核函数；卷积核；计算核", "AI / ML · Theory & Systems"),
            ("KV cache", "", "noun", "Cached attention key/value tensors from prior tokens to accelerate autoregressive decoding.", "KV 缓存", "AI / ML · LLM Inference"),
            ("latent", "ˈleɪtnt", "adjective", "Referring to unobserved, compressed hidden variables learned by a model.", "隐空间的；潜在的", "AI / ML · Representation"),
            ("layer normalization", "", "noun", "Normalizing activations across feature dimensions within each single token or sample.", "层归一化", "AI / ML · Transformers"),
            ("learning rate", "", "noun", "Step-size scalar controlling how much parameters move along the negative gradient each update.", "学习率", "AI / ML · Optimization"),
            ("LoRA", "", "noun", "Low-Rank Adaptation: parameter-efficient fine-tuning via trainable low-rank weight updates.", "低秩适配 (LoRA)", "AI / ML · PEFT"),
            ("loss function", "", "noun", "Differentiable scalar objective measuring discrepancy between model predictions and targets.", "损失函数", "AI / ML · Optimization"),
            ("manifold", "ˈmænɪfəʊld", "noun", "Low-dimensional smooth geometric subspace on which natural high-dimensional data concentrates.", "流形", "AI / ML · Theory"),
            ("matrix", "ˈmeɪtrɪks", "noun", "Two-dimensional numeric array encoding linear transformations or neural layer weights.", "矩阵", "AI / ML · Linear Algebra"),
            ("mixture of experts", "", "noun", "Sparse architecture routing each token to a small subset of specialized feed-forward subnetworks.", "混合专家模型 (MoE)", "AI / ML · Architecture"),
            ("multimodal", "", "adjective", "Processing or generating across multiple modalities such as text, images, audio, and video.", "多模态的", "AI / ML · Architecture"),
            ("normalization", "", "noun", "Rescaling inputs or layer activations to stabilized mean and variance for smoother optimization.", "归一化；标准化", "AI / ML · Deep Learning"),
            ("overfitting", "", "noun", "Memorizing training noise such that generalization performance degrades on unseen data.", "过拟合", "AI / ML · Generalization"),
            ("perceptron", "pəˈseptrɒn", "noun", "Single-layer linear binary classifier forming the classical building block of neural networks.", "感知机", "AI / ML · Deep Learning"),
            ("perplexity", "pəˈpleksəti", "noun", "Exponentiated average negative log-likelihood per token evaluating a language model.", "困惑度", "AI / ML · Evaluation"),
            ("policy", "ˈpɒləsi", "noun", "Mapping from environment states to actions or action probabilities in reinforcement learning.", "策略", "AI / ML · RL"),
            ("positional encoding", "", "noun", "Signal injected into token embeddings or attention scores to convey sequence order (e.g. RoPE).", "位置编码", "AI / ML · Transformers"),
            ("pretraining", "", "noun", "Large-scale self-supervised training on broad corpora before task-specific adaptation.", "预训练", "AI / ML · Training"),
            ("prompt", "prɒmpt", "noun", "Input instruction, context, or examples supplied to steer a generative model's output.", "提示词；Prompt", "AI / ML · LLM"),
            ("pruning", "ˈpruːnɪŋ", "noun", "Removing redundant weights, heads, or neurons to shrink model size and compute cost.", "剪枝", "AI / ML · Model Compression"),
            ("quantization", "ˌkwɒntaɪˈzeɪʃn", "noun", "Reducing numerical precision of weights or activations (e.g., FP16 → INT4) for efficiency.", "量化", "AI / ML · Model Compression"),
            ("RAG", "", "noun", "Retrieval-Augmented Generation: grounding LLM responses with retrieved external documents.", "检索增强生成 (RAG)", "AI / ML · LLM Systems"),
            ("red teaming", "", "noun", "Structured adversarial probing of an AI system to uncover safety, security, or bias failures.", "红队测试；对抗评测", "AI / ML · LLM Safety"),
            ("regularization", "", "noun", "Penalty or constraint discouraging overly complex models to improve generalization.", "正则化", "AI / ML · Generalization"),
            ("reinforcement learning", "", "noun", "Learning a decision policy by maximizing cumulative reward from environment interaction.", "强化学习", "AI / ML · RL"),
            ("rerank", "", "verb", "Re-scoring retrieved candidate passages with a stronger cross-encoder before generation.", "重排序", "AI / ML · Retrieval"),
            ("residual", "rɪˈzɪdʒuəl", "adjective", "Adding a layer's input directly to its output via a skip connection to ease deep gradient flow.", "残差的", "AI / ML · Deep Learning"),
            ("retrieval", "rɪˈtriːvl", "noun", "Searching an index of documents or embeddings to surface relevant context for a query.", "检索", "AI / ML · LLM Systems"),
            ("reward", "rɪˈwɔːd", "noun", "Scalar feedback signal evaluating an agent's action or model output in RL.", "奖励信号", "AI / ML · RL"),
            ("RLHF", "", "noun", "Reinforcement Learning from Human Feedback used to align model outputs with preferences.", "基于人类反馈的强化学习", "AI / ML · Alignment"),
            ("sampling", "ˈsɑːmplɪŋ", "noun", "Drawing tokens or data points probabilistically from a model's output distribution.", "采样", "AI / ML · Decoding"),
            ("scaling law", "", "noun", "Empirical power-law relationship linking model loss to parameter count, dataset size, and compute.", "缩放定律 (Scaling Law)", "AI / ML · LLM"),
            ("segmentation", "", "noun", "Assigning a semantic or instance class label to every pixel or region in an image.", "图像分割", "AI / ML · Vision"),
            ("self-attention", "", "noun", "Attention mechanism where queries, keys, and values all derive from the same sequence.", "自注意力", "AI / ML · Transformers"),
            ("softmax", "", "noun", "Normalized exponential mapping real logits into a categorical probability distribution.", "Softmax 函数；归一化指数函数", "AI / ML · Deep Learning"),
            ("speculative decoding", "", "noun", "Using a fast draft model to propose multiple tokens verified in parallel by a larger target model.", "投机解码", "AI / ML · LLM Inference"),
            ("supervised", "", "adjective", "Learning a mapping from inputs to outputs using labeled ground-truth examples.", "有监督的", "AI / ML · Supervised Learning"),
            ("temperature", "ˈtemprətʃə", "noun", "Scalar divisor on logits before softmax controlling output randomness vs determinism.", "温度参数", "AI / ML · Decoding"),
            ("tensor", "ˈtensə", "noun", "Multi-dimensional numeric array serving as the core data container in deep learning frameworks.", "张量", "AI / ML · Deep Learning"),
            ("tokenization", "", "noun", "Splitting text into subword, word, or character units mapped to vocabulary IDs.", "分词；词元化", "AI / ML · NLP"),
            ("top-p sampling", "", "noun", "Nucleus sampling restricting next-token draws to the smallest set whose cumulative probability reaches p.", "核采样 (Top-p)", "AI / ML · Decoding"),
            ("transfer learning", "", "noun", "Reusing representations learned on one task to accelerate learning on a related target task.", "迁移学习", "AI / ML · Training"),
            ("transformer", "trænsˈfɔːmə", "noun", "Neural architecture built around stacked self-attention and feed-forward blocks.", "Transformer 架构；变换器", "AI / ML · Deep Learning"),
            ("underfitting", "", "noun", "Insufficient model capacity or training causing high error on both training and unseen data.", "欠拟合", "AI / ML · Generalization"),
            ("unsupervised", "", "adjective", "Discovering structure, clusters, or distributions from unlabeled data.", "无监督的", "AI / ML · Unsupervised Learning"),
            ("vanishing gradient", "", "noun", "Exponential shrinkage of backpropagated gradients across deep layers impeding learning.", "梯度消失", "AI / ML · Optimization"),
            ("vector", "ˈvektə", "noun", "One-dimensional ordered array of numbers representing features, embeddings, or gradients.", "向量", "AI / ML · Linear Algebra"),
            ("vision", "ˈvɪʒn", "noun", "Computer vision: models and algorithms that interpret, classify, or generate images and video.", "计算机视觉", "AI / ML · Vision"),
            ("weight decay", "", "noun", "L2 regularization shrinking weights toward zero at each optimizer step to curb overfitting.", "权重衰减", "AI / ML · Optimization"),
            ("zero-shot", "", "adjective", "Performing a task directly from instructions without task-specific training examples.", "零样本的", "AI / ML · Prompting"),
        ],
    },
    {
        "id": "medicine-core",
        "name": "Medicine & Biology Core · MIT",
        "description": "High-frequency clinical medicine, anatomy, pharmacology, and biology terms extracted from MIT ECDICT (EN → ZH).",
        "domain": "Medicine",
        "license": "MIT",
        "attribution_url": ECDICT_URL,
        "ecdict_tags": ["[医]"],
        "ecdict_limit": 3500,
        "entries": [],
    },
    {
        "id": "finance-core",
        "name": "Finance & Economics Core · MIT",
        "description": "High-frequency finance, accounting, macroeconomics, and markets terminology from MIT ECDICT (EN → ZH).",
        "domain": "Finance",
        "license": "MIT",
        "attribution_url": ECDICT_URL,
        "ecdict_tags": ["[经]"],
        "ecdict_limit": 3000,
        "entries": [],
    },
    {
        "id": "law-core",
        "name": "Law & Legal Core · MIT",
        "description": "High-frequency legal, contracts, litigation, and statutory terminology from MIT ECDICT (EN → ZH).",
        "domain": "Law",
        "license": "MIT",
        "attribution_url": ECDICT_URL,
        "ecdict_tags": ["[法]"],
        "ecdict_limit": 2500,
        "entries": [],
    },
    {
        "id": "ru-zh-core",
        "name": "Russian-Chinese Core Vocabulary · MIT",
        "description": "High-frequency Russian-Chinese bilingual starter lexicon for everyday, academic, and STEM reading (RU → ZH).",
        "domain": "Russian-Chinese",
        "license": "MIT",
        "attribution_url": REPO_URL,
        "ecdict_tags": [],
        "ecdict_limit": 0,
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
            ("люди", "ˈlʲudʲɪ", "noun", "People; human beings (plural of человек).", "人们；大家", "Russian-Chinese · Core"),
            ("день", "dʲenʲ", "noun", "Day; daytime.", "天；白天", "Russian-Chinese · Core"),
            ("ночь", "notɕ", "noun", "Night.", "夜晚；黑夜", "Russian-Chinese · Core"),
            ("утро", "ˈutrə", "noun", "Morning.", "早晨；上午", "Russian-Chinese · Core"),
            ("вечер", "ˈvʲetɕɪr", "noun", "Evening.", "晚上；傍晚", "Russian-Chinese · Core"),
            ("год", "ɡot", "noun", "Year.", "年；岁", "Russian-Chinese · Core"),
            ("месяц", "ˈmʲesʲɪts", "noun", "Month; moon.", "月；月份；月亮", "Russian-Chinese · Core"),
            ("неделя", "nʲɪˈdʲelʲə", "noun", "Week.", "星期；周", "Russian-Chinese · Core"),
            ("сегодня", "sʲɪˈvodnʲə", "adverb", "Today.", "今天", "Russian-Chinese · Everyday"),
            ("завтра", "ˈzaftrə", "adverb", "Tomorrow.", "明天", "Russian-Chinese · Everyday"),
            ("вчера", "ftɕɪˈra", "adverb", "Yesterday.", "昨天", "Russian-Chinese · Everyday"),
            ("дело", "ˈdʲelə", "noun", "Matter; business; affair; deed.", "事情；事务；事业", "Russian-Chinese · Core"),
            ("работа", "rɐˈbotə", "noun", "Work; job; labor.", "工作；劳动；作品", "Russian-Chinese · Core"),
            ("жизнь", "ʐɨznʲ", "noun", "Life; existence.", "生活；生命", "Russian-Chinese · Core"),
            ("мир", "mʲir", "noun", "World; peace.", "世界；和平", "Russian-Chinese · Core"),
            ("страна", "strɐˈna", "noun", "Country; land; nation.", "国家；国土", "Russian-Chinese · Core"),
            ("город", "ˈɡorət", "noun", "City; town.", "城市；城镇", "Russian-Chinese · Core"),
            ("дом", "dom", "noun", "House; home; building.", "家；房子；大楼", "Russian-Chinese · Core"),
            ("семья", "sʲɪˈmʲja", "noun", "Family.", "家庭；家人", "Russian-Chinese · Core"),
            ("друг", "druk", "noun", "Friend.", "朋友", "Russian-Chinese · Core"),
            ("вода", "vɐˈda", "noun", "Water.", "水", "Russian-Chinese · Everyday"),
            ("еда", "jɪˈda", "noun", "Food; meal.", "食物；饭菜", "Russian-Chinese · Everyday"),
            ("деньги", "ˈdʲenʲɡʲɪ", "noun", "Money.", "钱；货币", "Russian-Chinese · Everyday"),
            ("вопрос", "vɐˈpros", "noun", "Question; issue; problem.", "问题；疑问", "Russian-Chinese · Core"),
            ("ответ", "ɐtˈvʲet", "noun", "Answer; reply; response.", "回答；答案；回复", "Russian-Chinese · Core"),
            ("слово", "ˈslovə", "noun", "Word; speech.", "词；话语", "Russian-Chinese · Core"),
            ("словарь", "slɐˈvarʲ", "noun", "Dictionary; vocabulary; lexicon.", "词典；字典；词汇表", "Russian-Chinese · Study"),
            ("язык", "jɪˈzɨk", "noun", "Language; tongue.", "语言；舌头", "Russian-Chinese · Study"),
            ("книга", "ˈknʲiɡə", "noun", "Book.", "书；书籍", "Russian-Chinese · Study"),
            ("текст", "tʲekst", "noun", "Text; passage.", "文本；正文；课文", "Russian-Chinese · Study"),
            ("статья", "stɐˈtʲja", "noun", "Article; paper; clause.", "文章；论文；条款", "Russian-Chinese · Academic"),
            ("университет", "ʊnʲɪvʲɪrsʲɪˈtʲet", "noun", "University.", "大学", "Russian-Chinese · Academic"),
            ("студент", "stʊˈdʲent", "noun", "University student.", "大学生；学生", "Russian-Chinese · Academic"),
            ("учитель", "ʊˈtɕitʲɪlʲ", "noun", "Teacher.", "老师；教师", "Russian-Chinese · Study"),
            ("наука", "nɐˈukə", "noun", "Science; scholarship.", "科学；学术", "Russian-Chinese · Academic"),
            ("исследование", "ɪsˈslʲedəvənʲɪjə", "noun", "Research; investigation; study.", "研究；调查", "Russian-Chinese · Academic"),
            ("теория", "tʲɪˈorʲɪjə", "noun", "Theory.", "理论；学说", "Russian-Chinese · Academic"),
            ("метод", "ˈmʲetət", "noun", "Method; approach.", "方法；手段", "Russian-Chinese · Academic"),
            ("результат", "rʲɪzʊlʲˈtat", "noun", "Result; outcome.", "结果；成果", "Russian-Chinese · Academic"),
            ("задача", "zɐˈdatɕə", "noun", "Task; problem; objective.", "任务；题目；目标", "Russian-Chinese · Academic"),
            ("решение", "rʲɪˈʂenʲɪjə", "noun", "Decision; solution.", "决定；解决方案", "Russian-Chinese · Academic"),
            ("модель", "mɐˈdʲelʲ", "noun", "Model.", "模型；型号", "Russian-Chinese · STEM"),
            ("алгоритм", "ɐlɡɐˈrʲitm", "noun", "Algorithm.", "算法", "Russian-Chinese · STEM"),
            ("данные", "ˈdanːɨjə", "noun", "Data; figures; facts.", "数据；资料", "Russian-Chinese · STEM"),
            ("информация", "ɪnfɐrˈmatsɨjə", "noun", "Information.", "信息；情报", "Russian-Chinese · STEM"),
            ("система", "sʲɪˈsʲtʲemə", "noun", "System.", "系统；体系", "Russian-Chinese · STEM"),
            ("программа", "prɐˈɡramːə", "noun", "Program; software; curriculum.", "程序；软件；大纲", "Russian-Chinese · STEM"),
            ("компьютер", "kɐmˈpʲjutər", "noun", "Computer.", "计算机；电脑", "Russian-Chinese · STEM"),
            ("сеть", "sʲetʲ", "noun", "Network; net; web.", "网络；网", "Russian-Chinese · STEM"),
            ("код", "kot", "noun", "Code.", "代码；编码", "Russian-Chinese · STEM"),
            ("функция", "ˈfʊnktsɨjə", "noun", "Function.", "函数；功能", "Russian-Chinese · STEM"),
            ("математика", "mətʲɪˈmatʲɪkə", "noun", "Mathematics.", "数学", "Russian-Chinese · STEM"),
            ("вероятность", "vʲɪrɐˈjatnəsʲtʲ", "noun", "Probability.", "概率；可能性", "Russian-Chinese · STEM"),
            ("ошибка", "ɐˈʂɨpkə", "noun", "Error; mistake; bug.", "错误；失误；故障", "Russian-Chinese · STEM"),
            ("перевод", "pʲɪrʲɪˈvot", "noun", "Translation; transfer.", "翻译；译文；转账", "Russian-Chinese · Study"),
            ("быть", "bɨtʲ", "verb", "To be; to exist.", "是；存在；在", "Russian-Chinese · Core"),
            ("иметь", "ɪˈmʲetʲ", "verb", "To have; to possess.", "有；拥有", "Russian-Chinese · Core"),
            ("делать", "ˈdʲelətʲ", "verb", "To do; to make.", "做；制作", "Russian-Chinese · Core"),
            ("мочь", "motɕ", "verb", "To be able to; can.", "能；可以", "Russian-Chinese · Core"),
            ("хотеть", "xɐˈtʲetʲ", "verb", "To want; to wish.", "想；想要", "Russian-Chinese · Core"),
            ("понимать", "pənʲɪˈmatʲ", "verb", "To understand; to comprehend.", "理解；明白；懂", "Russian-Chinese · Core"),
            ("знать", "znatʲ", "verb", "To know.", "知道；认识；懂得", "Russian-Chinese · Core"),
            ("думать", "ˈdumətʲ", "verb", "To think.", "想；思考；认为", "Russian-Chinese · Core"),
            ("говорить", "ɡəvɐˈrʲitʲ", "verb", "To speak; to talk; to say.", "说；讲；谈话", "Russian-Chinese · Core"),
            ("сказать", "skɐˈzatʲ", "verb", "To say; to tell (perfective).", "说；告诉", "Russian-Chinese · Core"),
            ("читать", "tɕɪˈtatʲ", "verb", "To read.", "读；阅读", "Russian-Chinese · Core"),
            ("писать", "pʲɪˈsatʲ", "verb", "To write.", "写；书写", "Russian-Chinese · Core"),
            ("учить", "ʊˈtɕitʲ", "verb", "To study; to learn; to teach.", "学习；教", "Russian-Chinese · Study"),
            ("работать", "rɐˈbotətʲ", "verb", "To work; to operate.", "工作；运行", "Russian-Chinese · Core"),
            ("видеть", "ˈvʲidʲɪtʲ", "verb", "To see.", "看见；看到", "Russian-Chinese · Core"),
            ("слышать", "ˈslɨʂətʲ", "verb", "To hear.", "听见；听到", "Russian-Chinese · Core"),
            ("идти", "ɪˈtʲːi", "verb", "To go (on foot); to walk.", "走；去；进行", "Russian-Chinese · Core"),
            ("жить", "ʐɨtʲ", "verb", "To live.", "生活；居住", "Russian-Chinese · Core"),
            ("любить", "lʲʊˈbʲitʲ", "verb", "To love; to like.", "爱；喜欢", "Russian-Chinese · Core"),
            ("помогать", "pəmɐˈɡatʲ", "verb", "To help; to assist.", "帮助；协助", "Russian-Chinese · Core"),
            ("использовать", "ɪsˈpolʲzəvətʲ", "verb", "To use; to utilize.", "使用；利用", "Russian-Chinese · Academic"),
            ("хорошо", "xərɐˈʂo", "adverb", "Well; good; all right.", "好；很好；行", "Russian-Chinese · Everyday"),
            ("плохо", "ˈploxə", "adverb", "Badly; poorly.", "不好；糟糕", "Russian-Chinese · Everyday"),
            ("очень", "ˈotɕɪnʲ", "adverb", "Very; very much.", "很；非常", "Russian-Chinese · Everyday"),
            ("сейчас", "sʲɪjˈtɕas", "adverb", "Now; right now.", "现在；立刻", "Russian-Chinese · Everyday"),
            ("всегда", "fsʲɪɡˈda", "adverb", "Always.", "总是；一直", "Russian-Chinese · Everyday"),
            ("никогда", "nʲɪkɐɡˈda", "adverb", "Never.", "从不；永不", "Russian-Chinese · Everyday"),
            ("новый", "ˈnovɨj", "adjective", "New.", "新的", "Russian-Chinese · Core"),
            ("старый", "ˈstarɨj", "adjective", "Old.", "旧的；老的", "Russian-Chinese · Core"),
            ("большой", "bɐlʲˈʂoj", "adjective", "Big; large; great.", "大的；巨大的", "Russian-Chinese · Core"),
            ("маленький", "ˈmalʲɪnʲkʲɪj", "adjective", "Small; little.", "小的", "Russian-Chinese · Core"),
            ("важный", "ˈvaʐnɨj", "adjective", "Important; significant.", "重要的", "Russian-Chinese · Academic"),
            ("простой", "prɐˈstoj", "adjective", "Simple; easy.", "简单的；普通的", "Russian-Chinese · Core"),
            ("сложный", "ˈsloʐnɨj", "adjective", "Complex; difficult; complicated.", "复杂的；困难的", "Russian-Chinese · Academic"),
            ("быстрый", "ˈbɨstrɨj", "adjective", "Fast; quick; rapid.", "快的；迅速的", "Russian-Chinese · Core"),
            ("точный", "ˈtotɕnɨj", "adjective", "Exact; precise; accurate.", "精确的；准确的", "Russian-Chinese · Academic"),
        ],
    },
    {
        "id": "de-zh-core",
        "name": "German-Chinese Core Vocabulary · MIT",
        "description": "Bundled offline high-frequency German-Chinese starter dictionary with IPA, gender/plural notes, English glosses, and Chinese translations (DE → EN/ZH).",
        "domain": "German-Chinese",
        "license": "MIT",
        "attribution_url": REPO_URL,
        "ecdict_tags": [],
        "ecdict_limit": 0,
        "entries": [
            ("hallo", "haˈloː", "interjection", "Informal greeting: hello, hi.", "你好；嗨", "German-Chinese · Everyday"),
            ("danke", "ˈdaŋkə", "interjection", "Expression of gratitude: thank you, thanks.", "谢谢", "German-Chinese · Everyday"),
            ("bitte", "ˈbɪtə", "particle", "Please; you are welcome; excuse me?", "请；不客气；请问", "German-Chinese · Everyday"),
            ("Entschuldigung", "ɛntˈʃʊldɪɡʊŋ", "noun", "Apology; excuse me (die Entschuldigung, pl. Entschuldigungen).", "对不起；打扰一下；道歉", "German-Chinese · Everyday"),
            ("ja", "jaː", "particle", "Affirmative response: yes.", "是；对", "German-Chinese · Everyday"),
            ("nein", "naɪ̯n", "particle", "Negative response: no.", "不；不是", "German-Chinese · Everyday"),
            ("vielleicht", "fiˈlaɪ̯çt", "adverb", "Perhaps; maybe.", "也许；可能", "German-Chinese · Everyday"),
            ("genau", "ɡəˈnaʊ̯", "adverb", "Exactly; precisely; accurate.", "精确地；正是如此", "German-Chinese · Everyday"),
            ("natürlich", "naˈtyːɐ̯lɪç", "adverb", "Of course; naturally; natural.", "当然；自然的", "German-Chinese · Everyday"),
            ("tschüss", "tʃʏs", "interjection", "Informal farewell: bye.", "再见；拜拜", "German-Chinese · Everyday"),
            ("willkommen", "vɪlˈkɔmən", "adjective", "Welcome.", "受欢迎的；欢迎", "German-Chinese · Everyday"),
            ("Prost", "pʁoːst", "interjection", "Cheers! (toast when drinking).", "干杯", "German-Chinese · Everyday"),
            ("Zeit", "tsaɪ̯t", "noun", "Time; period; tense (die Zeit, pl. Zeiten).", "时间；时期；时态", "German-Chinese · Core"),
            ("Tag", "taːk", "noun", "Day; daytime (der Tag, pl. Tage).", "天；白天；日子", "German-Chinese · Core"),
            ("Nacht", "naxt", "noun", "Night (die Nacht, pl. Nächte).", "夜晚；黑夜", "German-Chinese · Core"),
            ("Morgen", "ˈmɔʁɡn̩", "noun", "Morning (der Morgen, pl. Morgen).", "早晨；上午", "German-Chinese · Core"),
            ("Abend", "ˈaːbn̩t", "noun", "Evening (der Abend, pl. Abende).", "晚上；傍晚", "German-Chinese · Core"),
            ("Jahr", "jaːɐ̯", "noun", "Year (das Jahr, pl. Jahre).", "年；年份", "German-Chinese · Core"),
            ("Monat", "ˈmoːnat", "noun", "Month (der Monat, pl. Monate).", "月；月份", "German-Chinese · Core"),
            ("Woche", "ˈvɔxə", "noun", "Week (die Woche, pl. Wochen).", "星期；周", "German-Chinese · Core"),
            ("Stunde", "ˈʃtʊndə", "noun", "Hour; lesson (die Stunde, pl. Stunden).", "小时；课时", "German-Chinese · Core"),
            ("Minute", "miˈnuːtə", "noun", "Minute (die Minute, pl. Minuten).", "分钟", "German-Chinese · Core"),
            ("heute", "ˈhɔɪ̯tə", "adverb", "Today; nowadays.", "今天；如今", "German-Chinese · Everyday"),
            ("morgen", "ˈmɔʁɡn̩", "adverb", "Tomorrow.", "明天", "German-Chinese · Everyday"),
            ("gestern", "ˈɡɛstɐn", "adverb", "Yesterday.", "昨天", "German-Chinese · Everyday"),
            ("jetzt", "jɛtst", "adverb", "Now; at present.", "现在；立刻", "German-Chinese · Everyday"),
            ("immer", "ˈɪmɐ", "adverb", "Always; all the time.", "总是；一直", "German-Chinese · Everyday"),
            ("nie", "niː", "adverb", "Never.", "从不；永不", "German-Chinese · Everyday"),
            ("oft", "ɔft", "adverb", "Often; frequently.", "经常；常常", "German-Chinese · Everyday"),
            ("Mensch", "mɛnʃ", "noun", "Human being; person (der Mensch, pl. Menschen).", "人；人类", "German-Chinese · Core"),
            ("Leute", "ˈlɔɪ̯tə", "noun", "People (plural only: die Leute).", "人们；大家", "German-Chinese · Core"),
            ("Mann", "man", "noun", "Man; husband (der Mann, pl. Männer).", "男人；丈夫", "German-Chinese · Core"),
            ("Frau", "fʁaʊ̯", "noun", "Woman; wife; Mrs./Ms. (die Frau, pl. Frauen).", "女人；妻子；女士", "German-Chinese · Core"),
            ("Kind", "kɪnt", "noun", "Child (das Kind, pl. Kinder).", "孩子；儿童", "German-Chinese · Core"),
            ("Familie", "faˈmiːli̯ə", "noun", "Family (die Familie, pl. Familien).", "家庭；家人", "German-Chinese · Core"),
            ("Freund", "fʁɔɪ̯nt", "noun", "Friend; boyfriend (der Freund, pl. Freunde).", "朋友；男朋友", "German-Chinese · Core"),
            ("Name", "ˈnaːmə", "noun", "Name (der Name, gen. Namens, pl. Namen).", "名字；名称", "German-Chinese · Core"),
            ("Welt", "vɛlt", "noun", "World (die Welt, pl. Welten).", "世界", "German-Chinese · Core"),
            ("Leben", "ˈleːbn̩", "noun", "Life; existence (das Leben).", "生活；生命", "German-Chinese · Core"),
            ("Land", "lant", "noun", "Country; land; countryside (das Land, pl. Länder).", "国家；土地；农村", "German-Chinese · Core"),
            ("Stadt", "ʃtat", "noun", "City; town (die Stadt, pl. Städte).", "城市；城镇", "German-Chinese · Core"),
            ("Dorf", "dɔʁf", "noun", "Village (das Dorf, pl. Dörfer).", "村庄；乡村", "German-Chinese · Everyday"),
            ("Straße", "ˈʃtʁaːsə", "noun", "Street; road (die Straße, pl. Straßen).", "街道；马路", "German-Chinese · Everyday"),
            ("Weg", "veːk", "noun", "Way; path; route (der Weg, pl. Wege).", "道路；途径；方法", "German-Chinese · Core"),
            ("Platz", "plats", "noun", "Square; place; seat; space (der Platz, pl. Plätze).", "广场；位置；座位", "German-Chinese · Everyday"),
            ("Haus", "haʊ̯s", "noun", "House; building; home (das Haus, pl. Häuser).", "房子；房屋；大楼", "German-Chinese · Core"),
            ("Wohnung", "ˈvoːnʊŋ", "noun", "Apartment; flat (die Wohnung, pl. Wohnungen).", "公寓；住宅", "German-Chinese · Everyday"),
            ("Zimmer", "ˈtsɪmɐ", "noun", "Room (das Zimmer, pl. Zimmer).", "房间", "German-Chinese · Everyday"),
            ("Tür", "tyːɐ̯", "noun", "Door (die Tür, pl. Türen).", "门", "German-Chinese · Everyday"),
            ("Tisch", "tɪʃ", "noun", "Table; desk (der Tisch, pl. Tische).", "桌子；餐桌", "German-Chinese · Everyday"),
            ("Wasser", "ˈvasɐ", "noun", "Water (das Wasser).", "水", "German-Chinese · Everyday"),
            ("Essen", "ˈɛsn̩", "noun", "Food; meal (das Essen).", "食物；餐食", "German-Chinese · Everyday"),
            ("Brot", "bʁoːt", "noun", "Bread; loaf (das Brot, pl. Brote).", "面包", "German-Chinese · Everyday"),
            ("Kaffee", "ˈkafe", "noun", "Coffee (der Kaffee).", "咖啡", "German-Chinese · Everyday"),
            ("Geld", "ɡɛlt", "noun", "Money (das Geld, pl. Gelder).", "钱；货币", "German-Chinese · Everyday"),
            ("Preis", "pʁaɪ̯s", "noun", "Price; prize (der Preis, pl. Preise).", "价格；奖项", "German-Chinese · Everyday"),
            ("Arbeit", "ˈaʁbaɪ̯t", "noun", "Work; job; labor (die Arbeit, pl. Arbeiten).", "工作；劳动；论文", "German-Chinese · Core"),
            ("Beruf", "bəˈʁuːf", "noun", "Profession; occupation (der Beruf, pl. Berufe).", "职业；工作", "German-Chinese · Core"),
            ("Büro", "byˈʁoː", "noun", "Office (das Büro, pl. Büros).", "办公室；事务所", "German-Chinese · Everyday"),
            ("Geschäft", "ɡəˈʃɛft", "noun", "Shop; business; deal (das Geschäft, pl. Geschäfte).", "商店；生意；事务", "German-Chinese · Everyday"),
            ("Bahnhof", "ˈbaːnhoːf", "noun", "Train station (der Bahnhof, pl. Bahnhöfe).", "火车站", "German-Chinese · Everyday"),
            ("Flughafen", "ˈfluːkhaːfn̩", "noun", "Airport (der Flughafen, pl. Flughäfen).", "机场", "German-Chinese · Everyday"),
            ("Zug", "tsuːk", "noun", "Train; draft; move (der Zug, pl. Züge).", "火车；列车；特征", "German-Chinese · Everyday"),
            ("Auto", "ˈaʊ̯to", "noun", "Car; automobile (das Auto, pl. Autos).", "汽车", "German-Chinese · Everyday"),
            ("Ticket", "ˈtɪkət", "noun", "Ticket (das Ticket, pl. Tickets).", "票；车票；门票", "German-Chinese · Everyday"),
            ("Krankenhaus", "ˈkʁaŋkn̩haʊ̯s", "noun", "Hospital (das Krankenhaus, pl. Krankenhäuser).", "医院", "German-Chinese · Everyday"),
            ("Arzt", "aːɐ̯tst", "noun", "Doctor; physician (der Arzt, pl. Ärzte).", "医生；医师", "German-Chinese · Everyday"),
            ("Apotheke", "apoˈteːkə", "noun", "Pharmacy; drugstore (die Apotheke, pl. Apotheken).", "药店；药房", "German-Chinese · Everyday"),
            ("Polizei", "poliˈtsaɪ̯", "noun", "Police (die Polizei).", "警察；警方", "German-Chinese · Everyday"),
            ("Hilfe", "ˈhɪlfə", "noun", "Help; assistance (die Hilfe, pl. Hilfen).", "帮助；救助", "German-Chinese · Core"),
            ("Sprache", "ˈʃpʁaːxə", "noun", "Language; speech (die Sprache, pl. Sprachen).", "语言；言语", "German-Chinese · Study"),
            ("Wort", "vɔʁt", "noun", "Word; speech (das Wort, pl. Wörter/Worte).", "词；单词；话语", "German-Chinese · Study"),
            ("Wörterbuch", "ˈvœʁtɐbuːx", "noun", "Dictionary (das Wörterbuch, pl. Wörterbücher).", "词典；字典", "German-Chinese · Study"),
            ("Satz", "zats", "noun", "Sentence; clause; theorem; rate (der Satz, pl. Sätze).", "句子；定理；比率", "German-Chinese · Study"),
            ("Text", "tɛkst", "noun", "Text; passage (der Text, pl. Texte).", "文本；课文；正文", "German-Chinese · Study"),
            ("Buch", "buːx", "noun", "Book (das Buch, pl. Bücher).", "书；书籍", "German-Chinese · Study"),
            ("Seite", "ˈzaɪ̯tə", "noun", "Page; side (die Seite, pl. Seiten).", "页；页面；边", "German-Chinese · Study"),
            ("Übersetzung", "yːbɐˈzɛtsʊŋ", "noun", "Translation (die Übersetzung, pl. Übersetzungen).", "翻译；译文", "German-Chinese · Study"),
            ("Frage", "ˈfʁaːɡə", "noun", "Question (die Frage, pl. Fragen).", "问题；疑问", "German-Chinese · Core"),
            ("Antwort", "ˈantvɔʁt", "noun", "Answer; reply (die Antwort, pl. Antworten).", "回答；答案", "German-Chinese · Core"),
            ("Problem", "pʁoˈbleːm", "noun", "Problem; issue (das Problem, pl. Probleme).", "问题；难题", "German-Chinese · Core"),
            ("Lösung", "ˈløːzʊŋ", "noun", "Solution; answer (die Lösung, pl. Lösungen).", "解决办法；答案；溶液", "German-Chinese · Academic"),
            ("Aufgabe", "ˈaʊ̯fɡaːbə", "noun", "Task; exercise; assignment (die Aufgabe, pl. Aufgaben).", "任务；作业；题目", "German-Chinese · Academic"),
            ("Beispiel", "ˈbaɪ̯ʃpiːl", "noun", "Example (das Beispiel, pl. Beispiele).", "例子；范例", "German-Chinese · Study"),
            ("Übung", "ˈyːbʊŋ", "noun", "Exercise; practice (die Übung, pl. Übungen).", "练习；训练", "German-Chinese · Study"),
            ("Fehler", "ˈfeːlɐ", "noun", "Error; mistake; bug (der Fehler, pl. Fehler).", "错误；失误；故障", "German-Chinese · Core"),
            ("Grund", "ɡʁʊnt", "noun", "Reason; cause; ground (der Grund, pl. Gründe).", "原因；理由；地面", "German-Chinese · Academic"),
            ("Ergebnis", "ɛɐ̯ˈɡeːpnɪs", "noun", "Result; outcome (das Ergebnis, pl. Ergebnisse).", "结果；成果", "German-Chinese · Academic"),
            ("Ziel", "tsiːl", "noun", "Goal; target; destination (das Ziel, pl. Ziele).", "目标；目的地", "German-Chinese · Core"),
            ("Idee", "iˈdeː", "noun", "Idea; notion (die Idee, pl. Ideen).", "主意；想法；概念", "German-Chinese · Core"),
            ("Universität", "univɛʁziˈtɛːt", "noun", "University (die Universität, pl. Universitäten).", "大学", "German-Chinese · Academic"),
            ("Schule", "ˈʃuːlə", "noun", "School (die Schule, pl. Schulen).", "学校", "German-Chinese · Study"),
            ("Student", "ʃtuˈdɛnt", "noun", "University student (der Student, pl. Studenten).", "大学生；学生", "German-Chinese · Academic"),
            ("Lehrer", "ˈleːʁɐ", "noun", "Teacher (der Lehrer, pl. Lehrer).", "老师；教师", "German-Chinese · Study"),
            ("Wissenschaft", "ˈvɪsn̩ʃaft", "noun", "Science; scholarship (die Wissenschaft, pl. Wissenschaften).", "科学；学术", "German-Chinese · Academic"),
            ("Forschung", "ˈfɔʁʃʊŋ", "noun", "Research; investigation (die Forschung, pl. Forschungen).", "研究；科研", "German-Chinese · Academic"),
            ("Theorie", "teoˈʁiː", "noun", "Theory (die Theorie, pl. Theorien).", "理论；学说", "German-Chinese · Academic"),
            ("Methode", "meˈtoːdə", "noun", "Method; approach (die Methode, pl. Methoden).", "方法；方式", "German-Chinese · Academic"),
            ("Artikel", "aʁˈtiːkl̩", "noun", "Article; paper; grammatical article (der Artikel, pl. Artikel).", "文章；论文；冠词", "German-Chinese · Academic"),
            ("Prüfung", "ˈpʁyːfʊŋ", "noun", "Exam; test; check (die Prüfung, pl. Prüfungen).", "考试；检验", "German-Chinese · Study"),
            ("System", "zʏsˈteːm", "noun", "System (das System, pl. Systeme).", "系统；体系", "German-Chinese · STEM"),
            ("Programm", "pʁoˈɡʁam", "noun", "Program; software (das Programm, pl. Programme).", "程序；节目；计划", "German-Chinese · STEM"),
            ("Software", "ˈzɔftvɛːɐ̯", "noun", "Software (die Software).", "软件", "German-Chinese · STEM"),
            ("Computer", "kɔmˈpjuːtɐ", "noun", "Computer (der Computer, pl. Computer).", "计算机；电脑", "German-Chinese · STEM"),
            ("Netzwerk", "ˈnɛtsvɛʁk", "noun", "Network (das Netzwerk, pl. Netzwerke).", "网络；网状系统", "German-Chinese · STEM"),
            ("Daten", "ˈdaːtn̩", "noun", "Data (plural only: die Daten).", "数据；资料", "German-Chinese · STEM"),
            ("Information", "ɪnfɔʁmaˈtsi̯oːn", "noun", "Information (die Information, pl. Informationen).", "信息；消息", "German-Chinese · STEM"),
            ("Modell", "moˈdɛl", "noun", "Model (das Modell, pl. Modelle).", "模型；型号", "German-Chinese · STEM"),
            ("Algorithmus", "alɡoˈʁɪtmʊs", "noun", "Algorithm (der Algorithmus, pl. Algorithmen).", "算法", "German-Chinese · STEM"),
            ("Funktion", "fʊŋkˈtsi̯oːn", "noun", "Function (die Funktion, pl. Funktionen).", "函数；功能；作用", "German-Chinese · STEM"),
            ("Code", "koːt", "noun", "Code (der Code, pl. Codes).", "代码；编码", "German-Chinese · STEM"),
            ("Datei", "daˈtaɪ̯", "noun", "Computer file (die Datei, pl. Dateien).", "文件（计算机）", "German-Chinese · STEM"),
            ("Speicher", "ˈʃpaɪ̯çɐ", "noun", "Memory; storage (der Speicher, pl. Speicher).", "内存；存储器；仓库", "German-Chinese · STEM"),
            ("Schnittstelle", "ˈʃnɪtʃtɛlə", "noun", "Interface (die Schnittstelle, pl. Schnittstellen).", "接口；界面", "German-Chinese · STEM"),
            ("Technik", "ˈtɛçnɪk", "noun", "Technology; engineering; technique (die Technik).", "技术；工程；工艺", "German-Chinese · STEM"),
            ("Maschine", "maˈʃiːnə", "noun", "Machine (die Maschine, pl. Maschinen).", "机器；机械", "German-Chinese · STEM"),
            ("Energie", "enɛʁˈɡiː", "noun", "Energy (die Energie, pl. Energien).", "能量；能源；精力", "German-Chinese · STEM"),
            ("Kraft", "kʁaft", "noun", "Force; power; strength (die Kraft, pl. Kräfte).", "力；力量；动力", "German-Chinese · STEM"),
            ("Größe", "ˈɡʁøːsə", "noun", "Size; height; physical quantity (die Größe, pl. Größen).", "大小；尺寸；物理量", "German-Chinese · STEM"),
            ("Geschwindigkeit", "ɡəˈʃvɪndɪçkaɪ̯t", "noun", "Speed; velocity (die Geschwindigkeit, pl. Geschwindigkeiten).", "速度；速率", "German-Chinese · STEM"),
            ("Mathematik", "matemaˈtiːk", "noun", "Mathematics (die Mathematik).", "数学", "German-Chinese · STEM"),
            ("Wahrscheinlichkeit", "vaːɐ̯ˈʃaɪ̯nlɪçkaɪ̯t", "noun", "Probability; likelihood (die Wahrscheinlichkeit, pl. Wahrscheinlichkeiten).", "概率；可能性", "German-Chinese · STEM"),
            ("Statistik", "ʃtaˈtɪstɪk", "noun", "Statistics (die Statistik, pl. Statistiken).", "统计学；统计数据", "German-Chinese · STEM"),
            ("sein", "zaɪ̯n", "verb", "To be; to exist (ist, war, ist gewesen).", "是；存在；在", "German-Chinese · Core"),
            ("haben", "ˈhaːbn̩", "verb", "To have; to possess (hat, hatte, hat gehabt).", "有；拥有", "German-Chinese · Core"),
            ("werden", "ˈveːɐ̯dn̩", "verb", "To become; auxiliary for future and passive (wird, wurde, ist geworden).", "成为；变得；（将来/被动助动词）", "German-Chinese · Core"),
            ("können", "ˈkœnən", "verb", "Can; to be able to (kann, konnte, hat gekonnt).", "能；可以；会", "German-Chinese · Core"),
            ("müssen", "ˈmʏsn̩", "verb", "Must; to have to (muss, musste, hat gemusst).", "必须；不得不", "German-Chinese · Core"),
            ("wollen", "ˈvɔlən", "verb", "To want to (will, wollte, hat gewollt).", "想要；打算", "German-Chinese · Core"),
            ("sollen", "ˈzɔlən", "verb", "Should; to be supposed to (soll, sollte, hat gesollt).", "应当；应该；据说", "German-Chinese · Core"),
            ("dürfen", "ˈdʏʁfn̩", "verb", "May; to be allowed to (darf, durfte, hat gedurft).", "可以；被允许", "German-Chinese · Core"),
            ("mögen", "ˈmøːɡn̩", "verb", "To like; may (mag, mochte, hat gemocht).", "喜欢；可能", "German-Chinese · Core"),
            ("machen", "ˈmaxn̩", "verb", "To make; to do (macht, machte, hat gemacht).", "做；制作", "German-Chinese · Core"),
            ("tun", "tuːn", "verb", "To do; to act (tut, tat, hat getan).", "做；行动", "German-Chinese · Core"),
            ("gehen", "ˈɡeːən", "verb", "To go; to walk (geht, ging, ist gegangen).", "走；去；运行", "German-Chinese · Core"),
            ("kommen", "ˈkɔmən", "verb", "To come (kommt, kam, ist gekommen).", "来；到达", "German-Chinese · Core"),
            ("fahren", "ˈfaːʁən", "verb", "To drive; to travel by vehicle (fährt, fuhr, ist gefahren).", "驾驶；乘车去", "German-Chinese · Core"),
            ("fliegen", "ˈfliːɡn̩", "verb", "To fly (fliegt, flog, ist geflogen).", "飞；乘飞机", "German-Chinese · Core"),
            ("sehen", "ˈzeːən", "verb", "To see; to look (sieht, sah, hat gesehen).", "看；看见", "German-Chinese · Core"),
            ("hören", "ˈhøːʁən", "verb", "To hear; to listen (hört, hörte, hat gehört).", "听；听见", "German-Chinese · Core"),
            ("sprechen", "ˈʃpʁɛçn̩", "verb", "To speak; to talk (spricht, sprach, hat gesprochen).", "说；讲；交谈", "German-Chinese · Core"),
            ("sagen", "ˈzaːɡn̩", "verb", "To say; to tell (sagt, sagte, hat gesagt).", "说；告诉", "German-Chinese · Core"),
            ("fragen", "ˈfʁaːɡn̩", "verb", "To ask (fragt, fragte, hat gefragt).", "问；询问", "German-Chinese · Core"),
            ("antworten", "ˈantvɔʁtn̩", "verb", "To answer; to reply (antwortet, antwortete, hat geantwortet).", "回答；回复", "German-Chinese · Core"),
            ("lesen", "ˈleːzn̩", "verb", "To read (liest, las, hat gelesen).", "读；阅读", "German-Chinese · Study"),
            ("schreiben", "ˈʃʁaɪ̯bn̩", "verb", "To write (schreibt, schrieb, hat geschrieben).", "写；书写", "German-Chinese · Study"),
            ("lernen", "ˈlɛʁnən", "verb", "To learn; to study (lernt, lernte, hat gelernt).", "学习；学会", "German-Chinese · Study"),
            ("studieren", "ʃtuˈdiːʁən", "verb", "To study at university; to major in (studiert, studierte, hat studiert).", "上大学；攻读；研究", "German-Chinese · Academic"),
            ("verstehen", "fɛɐ̯ˈʃteːən", "verb", "To understand (versteht, verstand, hat verstanden).", "理解；明白；懂", "German-Chinese · Core"),
            ("wissen", "ˈvɪsn̩", "verb", "To know a fact (weiß, wusste, hat gewusst).", "知道；了解（事实）", "German-Chinese · Core"),
            ("kennen", "ˈkɛnən", "verb", "To know a person or place; to be familiar with (kennt, kannte, hat gekannt).", "认识；熟悉", "German-Chinese · Core"),
            ("denken", "ˈdɛŋkn̩", "verb", "To think (denkt, dachte, hat gedacht).", "想；思考；认为", "German-Chinese · Core"),
            ("glauben", "ˈɡlaʊ̯bn̩", "verb", "To believe; to think (glaubt, glaubte, hat geglaubt).", "相信；认为", "German-Chinese · Core"),
            ("arbeiten", "ˈaʁbaɪ̯tn̩", "verb", "To work; to function (arbeitet, arbeitete, hat gearbeitet).", "工作；运转", "German-Chinese · Core"),
            ("leben", "ˈleːbn̩", "verb", "To live; to be alive (lebt, lebte, hat gelebt).", "生活；活着", "German-Chinese · Core"),
            ("wohnen", "ˈvoːnən", "verb", "To reside; to live at (wohnt, wohnte, hat gewohnt).", "居住；住在", "German-Chinese · Everyday"),
            ("finden", "ˈfɪndn̩", "verb", "To find; to think (findet, fand, hat gefunden).", "找到；发现；觉得", "German-Chinese · Core"),
            ("geben", "ˈɡeːbn̩", "verb", "To give; es gibt = there is/are (gibt, gab, hat gegeben).", "给；提供；（es gibt）有", "German-Chinese · Core"),
            ("nehmen", "ˈneːmən", "verb", "To take (nimmt, nahm, hat genommen).", "拿；取；乘坐", "German-Chinese · Core"),
            ("bringen", "ˈbʁɪŋən", "verb", "To bring; to take to (bringt, brachte, hat gebracht).", "带来；送去", "German-Chinese · Core"),
            ("kaufen", "ˈkaʊ̯fn̩", "verb", "To buy; to purchase (kauft, kaufte, hat gekauft).", "买；购买", "German-Chinese · Everyday"),
            ("bezahlen", "bəˈtsaːlən", "verb", "To pay (bezahlt, bezahlte, hat bezahlt).", "支付；付款", "German-Chinese · Everyday"),
            ("helfen", "ˈhɛlfn̩", "verb", "To help (+ Dative; hilft, half, hat geholfen).", "帮助；协助", "German-Chinese · Core"),
            ("brauchen", "ˈbʁaʊ̯xn̩", "verb", "To need; to require (braucht, brauchte, hat gebraucht).", "需要", "German-Chinese · Core"),
            ("suchen", "ˈzuːxn̩", "verb", "To search; to look for (sucht, suchte, hat gesucht).", "寻找；搜索", "German-Chinese · Core"),
            ("öffnen", "ˈœfnən", "verb", "To open (öffnet, öffnete, hat geöffnet).", "打开；开放", "German-Chinese · Core"),
            ("schließen", "ˈʃliːsn̩", "verb", "To close; to shut; to conclude (schließt, schloss, hat geschlossen).", "关闭；得出结论", "German-Chinese · Core"),
            ("anfangen", "ˈanfaŋən", "verb", "To begin; to start (separable: fängt an, fing an, hat angefangen).", "开始", "German-Chinese · Core"),
            ("aufhören", "ˈaʊ̯fhøːʁən", "verb", "To stop; to cease (separable: hört auf, hörte auf, hat aufgehört).", "停止；结束", "German-Chinese · Core"),
            ("vergleichen", "fɛɐ̯ˈɡlaɪ̯çn̩", "verb", "To compare (vergleicht, verglich, hat verglichen).", "比较；对比", "German-Chinese · Academic"),
            ("verwenden", "fɛɐ̯ˈvɛndn̩", "verb", "To use; to utilize (verwendet, verwendete, hat verwendet).", "使用；采用", "German-Chinese · Academic"),
            ("gut", "ɡuːt", "adjective", "Good; well.", "好的；好地", "German-Chinese · Core"),
            ("schlecht", "ʃlɛçt", "adjective", "Bad; poor; badly.", "坏的；糟糕的", "German-Chinese · Core"),
            ("groß", "ɡʁoːs", "adjective", "Big; large; tall (comp. größer, sup. größt-).", "大的；高的", "German-Chinese · Core"),
            ("klein", "klaɪ̯n", "adjective", "Small; little; short.", "小的；矮的", "German-Chinese · Core"),
            ("neu", "nɔɪ̯", "adjective", "New.", "新的", "German-Chinese · Core"),
            ("alt", "alt", "adjective", "Old; aged (comp. älter).", "老的；旧的", "German-Chinese · Core"),
            ("jung", "jʊŋ", "adjective", "Young (comp. jünger).", "年轻的", "German-Chinese · Core"),
            ("lang", "laŋ", "adjective", "Long (comp. länger).", "长的；长久的", "German-Chinese · Core"),
            ("kurz", "kʊʁts", "adjective", "Short; brief (comp. kürzer).", "短的；简短的", "German-Chinese · Core"),
            ("schnell", "ʃnɛl", "adjective", "Fast; quick; rapid.", "快的；迅速的", "German-Chinese · Core"),
            ("langsam", "ˈlaŋzaːm", "adjective", "Slow; slowly.", "慢的；缓慢地", "German-Chinese · Core"),
            ("leicht", "laɪ̯çt", "adjective", "Easy; light (in weight).", "容易的；轻的", "German-Chinese · Core"),
            ("schwer", "ʃveːɐ̯", "adjective", "Heavy; difficult; serious.", "重的；困难的；严重的", "German-Chinese · Core"),
            ("einfach", "ˈaɪ̯nfax", "adjective", "Simple; easy; simply.", "简单的；容易的；简直", "German-Chinese · Core"),
            ("schwierig", "ˈʃviːʁɪç", "adjective", "Difficult; hard.", "困难的；棘手的", "German-Chinese · Academic"),
            ("komplex", "kɔmˈplɛks", "adjective", "Complex; intricate.", "复杂的；综合的", "German-Chinese · Academic"),
            ("wichtig", "ˈvɪçtɪç", "adjective", "Important; significant.", "重要的", "German-Chinese · Academic"),
            ("richtig", "ˈʁɪçtɪç", "adjective", "Right; correct; proper.", "正确的；对的", "German-Chinese · Core"),
            ("falsch", "falʃ", "adjective", "Wrong; false; incorrect.", "错误的；假的", "German-Chinese · Core"),
            ("möglich", "ˈmøːklɪç", "adjective", "Possible.", "可能的", "German-Chinese · Academic"),
            ("nötig", "ˈnøːtɪç", "adjective", "Necessary; required.", "必要的；需要的", "German-Chinese · Academic"),
            ("fertig", "ˈfɛʁtɪç", "adjective", "Ready; finished; done.", "准备好的；完成的", "German-Chinese · Everyday"),
            ("genug", "ɡəˈnuːk", "adverb", "Enough; sufficient.", "足够的；够", "German-Chinese · Core"),
            ("sehr", "zeːɐ̯", "adverb", "Very; very much.", "很；非常", "German-Chinese · Everyday"),
            ("mehr", "meːɐ̯", "adverb", "More.", "更多；更加", "German-Chinese · Core"),
            ("zusammen", "tsuˈzamən", "adverb", "Together.", "一起；共同", "German-Chinese · Core"),
        ],
    },
]


def parse_int(val: str) -> int:
    try:
        return int((val or "").strip())
    except ValueError:
        return 0


def escape_tsv(s: str) -> str:
    return (
        s.replace("\\", "\\\\")
        .replace("\t", "\\t")
        .replace("\r", "")
        .replace("\n", "\\n")
    )


def normalize_multiline(raw: str) -> str:
    if not raw:
        return ""
    text = raw.replace("\\r\\n", "\n").replace("\\n", "\n").replace("\r\n", "\n")
    return "\n".join(line.strip() for line in text.split("\n") if line.strip())


DOMAIN_BADGE_MAP = {
    "Computer Science": "CS · 计算机",
    "Math & Stats": "Math · 数学统计",
    "AI / ML": "AI / ML · 人工智能",
    "Medicine": "Med · 医学",
    "Finance": "Econ · 金融经济",
    "Law": "Law · 法律",
    "Russian-Chinese": "RU → ZH · 俄汉",
}

CURATED_POS_PREFIX = {
    "Computer Science": "CS",
    "Math & Stats": "Math",
    "AI / ML": "AI / ML",
    "Medicine": "Med",
    "Finance": "Econ",
    "Law": "Law",
    "Russian-Chinese": "RU → ZH",
}

LEADING_POS_RE = re.compile(
    r"^(?:(?:n|v|vt|vi|vbl|adj|a|s|adv|ad|r|prep|conj|pron|art|num|interj|int|aux|abbr|pl|pref|imp|na)\.|[nvsr]\s)\s*"
)
LEADING_BRACKET_RE = re.compile(r"^\[[^\]]+\]\s*")


def strip_leading_pos(line: str) -> str:
    return LEADING_POS_RE.sub("", line.strip()).strip()


def format_curated_entries(pack: dict) -> list[tuple[str, str, str, str, str, str]]:
    prefix = CURATED_POS_PREFIX.get(pack["domain"], pack["domain"])
    out = []
    for hw, phon, pos, defn, trans, note in pack["entries"]:
        pos_clean = pos.strip()
        if pos_clean and not pos_clean.startswith(prefix):
            pos_labeled = f"{prefix} · {pos_clean}"
        else:
            pos_labeled = pos_clean or DOMAIN_BADGE_MAP.get(pack["domain"], pack["domain"])
        out.append((hw, phon, pos_labeled, defn, trans, note))
    return out


def extract_domain_entries_from_ecdict(ecdict_csv: Path, pack: dict) -> list[tuple[str, str, str, str, str, str]]:
    limit = int(pack.get("ecdict_limit") or 0)
    if limit <= 0 or not ecdict_csv.is_file():
        return []

    tags: list[str] = pack.get("ecdict_tags") or []
    def_re = re.compile(pack["ecdict_def_regex"], re.I) if pack.get("ecdict_def_regex") else None
    word_re = re.compile(pack["ecdict_word_regex"], re.I) if pack.get("ecdict_word_regex") else None
    domain_name = pack["domain"]
    domain_badge = DOMAIN_BADGE_MAP.get(domain_name, domain_name)

    scored: list[tuple[int, str, str, str, str, str, str]] = []
    seen: set[str] = {e[0].lower() for e in pack["entries"]}

    with open(ecdict_csv, "r", encoding="utf-8-sig", newline="") as f:
        for row in csv.DictReader(f):
            hw = (row.get("word") or "").strip()
            if not hw or len(hw) > 48:
                continue
            low = hw.lower()
            if low in seen:
                continue
            trans_raw = normalize_multiline(row.get("translation") or "")
            if not trans_raw:
                continue
            defn_raw = normalize_multiline(row.get("definition") or "")

            matched_tag = None
            for t in tags:
                if t in trans_raw:
                    matched_tag = t
                    break
            matched_def = bool(def_re and defn_raw and def_re.search(defn_raw))
            matched_word = bool(word_re and word_re.search(low))
            if not (matched_tag or matched_def or matched_word):
                continue

            # Emit clean, unmistakable domain terminology under `domain_badge` (`CS · 计算机`,
            # `Math · 数学统计`, `AI / ML · 人工智能`, etc.) — never mix unrelated general-English
            # WordNet glosses (e.g. baseball/geology/seed/commodities) into domain packs.
            trans_lines = [l for l in trans_raw.split("\n") if not l.startswith("[网络]")]
            if not trans_lines:
                continue
            if matched_tag:
                dom_lines = []
                for l in trans_lines:
                    if l.startswith(matched_tag):
                        cleaned = l[len(matched_tag):].strip()
                        if cleaned:
                            dom_lines.append(cleaned)
                if not dom_lines:
                    continue
                clean_trans = "；".join(dom_lines)
                clean_defn = ""
                clean_pos = domain_badge
            elif matched_def:
                # Keep ONLY the domain-matching English gloss line (e.g. `(mathematics) ...`)
                # and prefer any `[数]`/`[统]`/`[计]` Chinese line; strip raw POS prefixes so
                # the clear `domain_badge` stays intact in the UI.
                matching_defs = [
                    strip_leading_pos(l)
                    for l in defn_raw.split("\n")
                    if def_re and def_re.search(l)
                ]
                matching_defs = [d for d in matching_defs if d]
                pref_zh = [
                    LEADING_BRACKET_RE.sub("", l).strip()
                    for l in trans_lines
                    if l.startswith(("[数]", "[统]", "[计]"))
                ]
                pref_zh = [z for z in pref_zh if z]
                if pref_zh:
                    clean_trans = "；".join(pref_zh)
                else:
                    fallback_zh = [
                        strip_leading_pos(l)
                        for l in trans_lines
                        if not l.startswith("[")
                    ]
                    fallback_zh = [z for z in fallback_zh if z]
                    if not fallback_zh:
                        continue
                    clean_trans = fallback_zh[0]
                clean_defn = matching_defs[0] if matching_defs else ""
                clean_pos = domain_badge
            else:
                # Unambiguous technical term matched by `ecdict_word_regex` (e.g. `ml-ai`):
                # prefer `[计]`/`[数]`/`[统]` Chinese lines, otherwise clean Chinese meaning;
                # keep at most 1 concise cleaned English gloss and clear `domain_badge`.
                pref_zh = [
                    LEADING_BRACKET_RE.sub("", l).strip()
                    for l in trans_lines
                    if l.startswith(("[计]", "[数]", "[统]"))
                ]
                pref_zh = [z for z in pref_zh if z]
                if pref_zh:
                    clean_trans = "；".join(pref_zh)
                    clean_defn = ""
                else:
                    fallback_zh = [
                        strip_leading_pos(l)
                        for l in trans_lines
                        if not l.startswith("[")
                    ]
                    fallback_zh = [z for z in fallback_zh if z]
                    if not fallback_zh:
                        continue
                    clean_trans = "；".join(fallback_zh[:2])
                    first_def = strip_leading_pos(defn_raw.split("\n")[0]) if defn_raw else ""
                    clean_defn = first_def
                clean_pos = domain_badge

            oxford = (row.get("oxford") or "").strip() == "1"
            collins = parse_int(row.get("collins") or "")
            frq = parse_int(row.get("frq") or "")
            bnc = parse_int(row.get("bnc") or "")
            word_count = len(hw.split())

            # Prefer high-frequency, concise 1-2 word core terms over obscure 5-word phrases
            score = 0
            if word_count == 1:
                score += 20_000
            elif word_count == 2:
                score += 12_000
            elif word_count == 3:
                score += 4_000
            if oxford:
                score += 30_000
            if collins > 0:
                score += collins * 5_000
            if 1 <= frq <= 50_000:
                score += max(0, 50_000 - frq)
            if 1 <= bnc <= 50_000:
                score += max(0, 50_000 - bnc)
            if defn_raw:
                score += 3_000
            if matched_word:
                score += 15_000

            seen.add(low)
            phon = (row.get("phonetic") or "").strip()
            scored.append((score, hw, phon, clean_pos, clean_defn, clean_trans, domain_name))

    scored.sort(key=lambda x: (-x[0], x[1].lower()))
    chosen = scored[:limit]
    return [(hw, phon, pos, defn, trans, note) for _, hw, phon, pos, defn, trans, note in chosen]


def write_hydict_pack(out_path: Path, pack: dict, entries: list[tuple[str, str, str, str, str, str]]) -> tuple[int, str]:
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
    sorted_entries = sorted(entries, key=lambda x: x[0].lower())
    tmp = out_path.with_suffix(out_path.suffix + ".tmp")
    with open(tmp, "wb") as raw_f:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw_f, compresslevel=9, mtime=0) as gz:
            gz.write(f"# hydict-tsv-v1\t{meta_header}\n".encode("utf-8"))
            gz.write(b"headword\tphonetic\tpos\tdefinition\ttranslation\tdomain_or_note\n")
            for hw, phon, pos, defn, trans, note in sorted_entries:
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
        "--ecdict",
        type=Path,
        default=Path(".tools/scratch/ecdict/ecdict.csv"),
        help="Optional local MIT ecdict.csv for extracting multi-thousand-entry domain packs",
    )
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

    # Verified upstream full open-source dictionaries (MIT & CC BY-SA 4.0)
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
                "attribution_url": ECDICT_URL,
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
                "entry_count": 125571,
                "size_bytes": 3990778,
                "license": "CC BY-SA 4.0",
                "attribution_url": "https://www.mdbg.net/chinese/dictionary?page=cc-cedict",
                "download_url": "https://www.mdbg.net/chinese/export/cedict/cedict_1_0_ts_utf-8_mdbg.txt.gz",
                # MDBG regenerates this URL; the app validates its exact HTTPS origin,
                # gzip, CC-CEDICT header, every entry, and bounded entry count.
                "sha256": "",
            },
            {
                "id": "handedict-zh-de",
                "name": "HanDeDict Chinese ↔ German (161k) · CC BY-SA 3.0",
                "description": "Community-maintained Chinese-German dictionary (gugray/HanDeDict) with Pinyin, Simplified & Traditional headwords, and bidirectional Chinese ↔ German lookup.",
                "domain": "German-Chinese",
                "format": "cedict",
                "filename": "handedict.u8",
                "bundled_resource": None,
                "entry_count": 161292,
                "size_bytes": 61781393,
                "license": "CC BY-SA 3.0",
                "attribution_url": "https://handedict.zydeo.net/",
                "download_url": "https://raw.githubusercontent.com/gugray/HanDeDict/d75d5cb8657dd48eff8d139ac93dea3d580272c4/handedict.u8",
                "sha256": "7444cbbb7000472a1bd1785dfd05aee74e915ccd34bad8c06f895f8bc35be3e3",
            },
        ]
    )

    for pack in CURATED_PACKS:
        extra = extract_domain_entries_from_ecdict(args.ecdict, pack)
        combined = format_curated_entries(pack) + extra
        filename = f"{pack['id']}.hydict.tsv.gz"
        out_path = args.out_dir / filename
        size_bytes, sha256 = write_hydict_pack(out_path, pack, combined)
        manifest_packs.append(
            {
                "id": pack["id"],
                "name": pack["name"],
                "description": pack["description"],
                "domain": pack["domain"],
                "format": "hydict",
                "filename": filename,
                "bundled_resource": f"packs/{filename}",
                "entry_count": len(combined),
                "size_bytes": size_bytes,
                "license": pack["license"],
                "attribution_url": pack["attribution_url"],
                "download_url": f"{REPO_RELEASES_BASE}/{filename}",
                "sha256": sha256,
            }
        )
        print(f"Built {out_path}: {len(combined):,} entries, {size_bytes:,} bytes, sha256={sha256}")

    manifest = {
        "schema_version": 1,
        "catalog_revision": 3,
        "remote_manifest_url": f"{REPO_RELEASES_BASE}/open_packs_manifest.json",
        "packs": manifest_packs,
    }
    args.manifest.parent.mkdir(parents=True, exist_ok=True)
    args.manifest.write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"Wrote manifest {args.manifest} with {len(manifest_packs)} packs.")


if __name__ == "__main__":
    main()
