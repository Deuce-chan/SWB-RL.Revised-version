[English](README.md) | [简体中文](README.zh-CN.md)

# SWB RL

> **非官方开源研究项目。** 本项目自行编写的规则引擎、训练代码、测试、
> UI 和文档采用 MIT License。Shadowverse: Worlds Beyond（影之诗：超凡世界）
> 的卡牌名称、文本及其他游戏内容不属于 MIT 授权范围，详见
> [第三方声明](THIRD_PARTY_NOTICES.md)。

SWB RL 是一个面向 Shadowverse: Worlds Beyond（下文简称 SWB）的确定性规则
引擎、PettingZoo/Gym 兼容强化学习环境，以及使用收益感知 PFSP 对手采样的
多随机种子 PPO League 训练平台。

本仓库提供规则引擎、数据库、测试及本地对战界面。卡图、音频和训练模型不随本修订版发布。

## 关于本修订版

本项目基于 [jacklee12312/SWB-RL](https://github.com/jacklee12312/SWB-RL) 的 `193e704` 提交，修订了卡牌效果、结算顺序、胜负判定和 AI 可见信息。以下文档区分了测试示例与暂定裁定，属于非官方实现说明。

**规则变更与问答** · [日本語版](docs/rule-revisions.ja.md) · [English](docs/rule-revisions.md)

[在 Ko-fi 上支持本项目](https://ko-fi.com/duecechan)

## 快速开始

请在当前 `main` 分支或其 ZIP 解压后的项目根目录运行。原始 v1 标签早于本次文档修订。使用 Windows、PowerShell 和 Python 3.12 即可验证，无需下载模型、研究报告或重新构建数据库。

```powershell
py -3.12 -m venv .venv
$env:PYTHONUTF8 = "1"
.\.venv\Scripts\python.exe -m pip install -e ".[rl]"
.\.venv\Scripts\python.exe -m unittest tests.test_rotation_catalog tests.test_rotation_snapshot tests.test_rotation09 tests.test_rotation10 tests.test_evidence tests.test_spell_necromancy_timing tests.test_simultaneous_lethal tests.test_fusion_privacy tests.test_discard_privacy tests.test_invocation.RealSandalphonInvocationTests
.\.venv\Scripts\python.exe -m compileall -q swb scripts tests
.\.venv\Scripts\python.exe -m scripts.rl_mixed_match --seed 20261220 --validate-invariants --output rotation-smoke.log
```

测试通过时显示 `OK`，对战记录保存在 `rotation-smoke.log`。以上命令验证卡池和部分规则回归案例。完整研究测试及 `scripts.report_full_pool_gate` 还需要独立的训练模型、运行清单和本地报告。该命令只汇总已有证据，无法重新运行一万场对战。

## 当前项目状态

本次快照包含 **516 张可组牌卡牌**，包括基础卡、第 5 至 10 弹及第 1 弹特例「ストームブラスト」（10131320）。SQLite 共保存 982 个条目，其中包含轮换范围外的卡牌和 95 个生成卡条目。详见[卡包配置](data/rotation_packs.json)与[例外规则](swb/db/repository.py)。本快照不会自动跟随游戏更新。

在 [0399c3c](https://github.com/Deuce-chan/SWB-RL.Revised-version/commit/0399c3cdcd7067756144267af81fa4bdca902465) 的 516 张卡环境中，全部 49 种有序职业组合共完成 **10,000 场** 对战。下载 [rotation-516-sampling-10000-0399c3c.json.gz](https://github.com/Deuce-chan/SWB-RL.Revised-version/releases/download/Deicide-in-Nacreheim-v1.0.0-rotation/rotation-516-sampling-10000-0399c3c.json.gz)。随机合法行动 9,804 场，策略模型 196 场。旧模型与新规则不兼容，因此在新规则下用 CPU 重新训练了 4,096 步的 PPO 测试模型。98 次回放全部一致。907,288 次行动掩码检查均匹配，无非法行动、占位事件、异常或提前截断。全部 516 张卡均出现在牌组中。逐卡效果仍需专项测试。

对战种子为 120012，训练种子为 20261219。报告仅保留模型文件名及摘要，不附带模型。

`rotation-516-sampling-10000-0399c3c.json.gz` SHA-256 · `6699b246956c91736ac1544b432faba016e2d841745c7acecc4a76103303ccd9`

### 历史记录

[发布页](https://github.com/Deuce-chan/SWB-RL.Revised-version/releases/tag/Deicide-in-Nacreheim-v1.0.0-rotation)提供 [rotation-516-sampling-10000.json.gz](https://github.com/Deuce-chan/SWB-RL.Revised-version/releases/download/Deicide-in-Nacreheim-v1.0.0-rotation/rotation-516-sampling-10000.json.gz)。这份 516 张卡的历史记录包含 10,000 场对战（随机合法行动 9,804 场、策略模型 196 场）、98 次回放核验及 910,018 次行动掩码检查。模型路径仅保留文件名。此后规则又有修改，不能将历史结果视为当前提交的测试结果。`upstream-735-` 文件为上游旧版记录，包含一次失败的测试。

压缩文件 SHA-256 为 `78984c835bf61efd16dc43c91ab508460aaab8ed27989a8f18b9531dc95e4189`。

## 上游历史资料

以下内容保留原项目的中文说明。旧卡池、模型、验证数量和续训方式适用于当时的研究环境。验证本修订版时请使用上方的快速开始步骤。

<details>
<summary>原版训练平台、对战界面和研究记录</summary>


### RL 接口

当前公开训练合同为：

- 策略架构：`entity_action_v1`；
- observation：`observation-v4.1`；
- action：`action-112-v2`；
- 对局配置：官方七职业、七套牌分布；
- 默认奖励：稀疏终局奖励；
- 对手采样：共享跨 seed 对手池上的 Hard PFSP；
- 每个 checkpoint 都嵌入动作布局、观察结构、卡牌词表、规则和训练池 hash。

如果 checkpoint 与当前引擎合同不兼容，训练会直接拒绝加载，而不是在结构
已经变化时悄悄续训。

### 最新稳定 League generation

Generation 1 是仓库中第一代完整发布的演化 PFSP 群体，于 2026-08-05 通过
全部发布门槛。它包含 `20260903` 到 `20260908` 六条独立谱系：

| Seed | Agent steps | Checkpoint SHA-256 |
| --- | ---: | --- |
| 20260903 | 1,251,592 | `c3b7b689cd9d8ebece200edec37f666488e55dfe4dcaf6f58ca547f67c39a5ae` |
| 20260904 | 1,250,138 | `261dc0daaef9c12cd595aea37ec6f78563c2f802694897d9e964f65f190e3f12` |
| 20260905 | 1,252,604 | `b967adbb6dc1234002d089f8d14aec9bbbfd2a6f3b8ccdfe1940fa82e34792bd` |
| 20260906 | 1,251,765 | `8c3da19d22b8a3618c52963c17c27c7fcb8fa45a0be52ddd2aba7f7236911e4b` |
| 20260907 | 1,251,450 | `37d81b4984f1fddc1db4ca2a35c861059526bc4306db84449b50ffa4eba687c4` |
| 20260908 | 1,251,217 | `ed82c9230e4a62bb20ada59ce6c307f0a1f34575bee46b16fd3e30fbb2f528bc` |

该 generation 的活跃模型评估共 2,940 局，即 15 个不重复配对 × 每组 196 局。
uniform-population 最差分数为 `0.4600`。六条谱系对各自父代验证的平均分为
`0.5238`，最低谱系分为 `0.4949`，全部通过非退化门槛。训练记录中非法动作、
action mask 不一致、NaN/Inf 和截断局均为 0。

机器可读记录位于：
`data/reports/league_training/generations/generation_001/`。
详细研究交接说明见
[当前研究状态](docs/CURRENT_RESEARCH_STATE.md)。

## PFSP / League 是怎么工作的

当前活跃群体有六条独立 seed 谱系。每一代会把六个模型依次增加约 250,000
agent steps。某个模型训练时，不只和自己的旧 checkpoint 对局，也会从共享的
跨 seed 对手池中按历史胜率采样；Hard PFSP 会提高“有学习价值、尚未稳定击败”
的对手权重，同时保留受限的历史档案来减少遗忘。

一个 generation 只有在以下条件全部完成后才算发布：

1. 六条谱系都完成训练；
2. 六个活跃模型完成 15 组两两对局，每组 196 局；
3. 六条谱系分别完成父代验证；
4. 非法动作、mask、NaN/Inf 和截断安全检查通过；
5. 到期的历史遗忘审计通过；
6. 注册的 generation stopping gate 通过。

仅仅生成了六个新 `.pt` 文件不代表新一代已经发布。

安装 Release 后，可以继续基线队列：

```powershell
python -m scripts.run_ppo_league_generations --max-target-generation 8
```

runner 会读取已有的不可变 generation 报告，跳过已经验证的工作，并在存在
partial checkpoint 时恢复。实验 NFSP、DeepNash、奖励预测或 Oracle Guiding
等新算法时，应另开分支并使用独立的报告和 checkpoint 根目录，不要覆盖此基线。

## 本地人机对战 UI

本地 UI 支持：

- 人类对 PPO 对战、换牌和所有当前合法命令/选择动作；
- 双方场面和公共资源展示，只在实时对局中显示人类手牌；
- 固定牌组二维码配置和可选择的 PPO checkpoint；
- 对局动作、完整状态、合法动作和解析时间线的原子化保存；
- 已完成对局中的 AI 手牌、logits、归一化概率、所选动作和 value 估计回看；
- 攻击、伤害、法术、护符、召唤、进化、破坏、治疗和胜负的轻量动画；
- 本地卡图目录，不把图片复制进前端构建产物。

首次安装前端依赖后启动：

```powershell
cd simulator-ui
npm install
cd ..
python -m scripts.run_match_simulator
```

服务默认递归搜索 `data/checkpoints/` 下的 `.pt` 文件。训练历史、调参、初始化
和 preflight 产物不会出现在 UI 模型列表中；API 只能加载启动时建立的模型目录，
不能用外部请求传入任意磁盘路径。

每一步对局会保存到被 Git 忽略的 `data/match_history/`。开始新对局时，未结束的
旧记录会标记为 abandoned，而不会被覆盖。这里可能包含双方隐藏信息，公开或上传
前请先做隐私审查。

启动参数示例：

```powershell
python -m scripts.run_match_simulator `
  --checkpoint path/to/model.pt `
  --checkpoint-directory data/checkpoints `
  --device cuda `
  --frontend-port 3002 `
  --port 8000
```

当前 UI 是本地研究工具。不要在缺少认证、限流、输入校验和生产部署审查的情况下，
把它直接暴露到公网。

## 战术回放评估集

在 UI 中发现的策略问题可以固化为 `data/tactical_scenarios/` 下的确定性案例。
每个案例保存固定牌组、match seed、动作前缀、目标决策状态 hash，以及语义化的
偏好/反偏好动作。标签按卡牌和动作类型描述，不依赖临时 `entity_id`。

对循环网络 checkpoint 评分时，评估器会用该玩家此前真实采取的动作进行
teacher forcing，先恢复目标时刻的隐藏状态，再比较动作概率。例如：

```powershell
python -m scripts.evaluate_tactical_suite `
  --case data/tactical_scenarios/TACT-SE-0001-empty-board-storm.json `
  --checkpoint path/to/first.pt `
  --checkpoint path/to/second.pt `
  --device cuda `
  --output data/reports/tactical_suite/evaluation.json
```

这些标签用于回归检查“某个场面下应该更偏好什么”，不声称某一步必然赢得整局。
格式和提取流程见
[战术案例说明](data/tactical_scenarios/README.md)。

## 确定性与架构边界

规则引擎和 RL 动作编号是分离的：

```text
玩家意图 commands
        ↓
确定性规则解析 resolution
        ↓
状态变化 state + 事实 events
        ↓
RL environment 编码 observation / action mask / reward
```

核心原则包括：

- 引擎自有的 seeded RNG 是游戏随机性的唯一来源；
- 相同 seed、牌组和命令序列必须复现相同结果；
- 非法命令和非法 RL action 不得修改状态；
- 实体使用稳定 `entity_id`，场上位置只是展示槽位；
- `action_mask()` 必须与真实可执行命令一致；
- 对手隐藏手牌内容和牌库顺序不得进入 observation；
- 卡牌特有行为优先写成 `trigger → condition → target → operation` 的结构化规则，
  而不是在共享引擎中堆叠卡牌 ID 判断。

主要代码边界：

| 路径 | 作用 |
| --- | --- |
| `swb/db/` | 数据库 schema、导入与卡牌查询 |
| `swb/engine/state.py` | 对局可变状态、区域与实体 |
| `swb/engine/commands.py` | 规则核心接受的玩家意图 |
| `swb/engine/events.py` | 解析过程中发生的事实 |
| `swb/engine/effects.py` | 通用效果与目标原语 |
| `swb/engine/card_rules.py` | 结构化卡牌规则加载 |
| `swb/engine/abilities.py` | 关键词注册与通用行为 |
| `swb/engine/resolution.py` | 命令校验和确定性解析 |
| `swb/engine/environment.py` | RL observation、action、mask 和 reward |
| `data/rules/` | 可审计的卡牌特有规则 |
| `scripts/` | 数据库、对局、训练、评估和报告入口 |
| `tests/` | 行为合同与回归测试 |

## 数据库

仓库已经提交 `data/cards.sqlite3`，普通使用者不需要先重建数据库。需要从当前
JSON 重建时执行：

```powershell
cargo run --locked --release --manifest-path rust/Cargo.toml --bin import_cards
```

需要从上游 SVA 数据刷新时，请先阅读英文 README 中的刷新说明和审计要求。
数据更新可能改变卡牌文本、规则 hash、训练池和 checkpoint 兼容性，不能把它
当成无影响的普通资源更新。

## 开发与验证

完整测试依赖额外的本地研究文件。当前版本请参见上方的快速开始。

```powershell
python -m unittest discover -s tests -v
python -m compileall -q swb scripts tests
```

如果修改了合法动作、解析、卡牌、目标、战斗、回合或 observation，还应执行：

```powershell
python -m scripts.random_self_play --games 100
python -m scripts.rl_mixed_match --output data/rl_mixed_match.log
```

对共享引擎进行大范围修改时，应把随机自博弈提高到 1,000 局。不要声称未实际
执行的命令已经通过。

</details>

## 已知局限

- 目前模型已经能完成基本合法出牌和进攻，但尚未证明具备稳定的高水平战术能力；
  长期资源规划、进化规划和跨回合决策仍然偏弱。
- 战术评估集规模还小，需要继续从人工审查的真实回放和确定性合成场面扩充。
- 六谱系群体是可复现研究基线，不是 PFSP 已优于 NFSP、DeepNash、
  Global Reward Prediction 或 Oracle Guiding 的证据。
- 覆盖报告代表现有规则和测试所证明的范围，不等于对未验证边界作保证。
- 卡图和音频不发布；UI 可以读取用户放入 `data/card_images/` 的本地图片。
- 本地对战 UI 尚未按照生产级公网服务进行加固。

## 开源许可与第三方内容

本项目作者自行编写的源代码与文档使用 [MIT License](LICENSE)。MIT 许可并不
自动覆盖第三方材料：

- Shadowverse: Worlds Beyond、商标、卡牌名称、卡牌文本、美术和音频归各自
  权利人所有；
- `shadowverse_cards.json` 与 `data/cards.sqlite3` 是用于互操作、规则引擎和
  回归测试的社区汇总数据；发布它们不代表作者拥有或能够重新许可底层游戏内容；
- Python 与 JavaScript 依赖继续遵循各自许可证；
- 仓库不发布卡图和音频。

如需修正来源、署名或移除内容，请提交 issue。完整声明见
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

## 参与贡献

欢迎提交规则、测试、UI、训练和文档改进。项目优先保证准确性、确定性和可复现性，
不追求把未验证语义快速标记成“已支持”。提交 PR 前请阅读
[CONTRIBUTING.md](CONTRIBUTING.md)，并说明：

- 改变了什么行为；
- 实际运行了哪些测试；
- 是否影响确定性或 checkpoint 兼容性；
- 还保留哪些未支持语义。

安全问题请按 [SECURITY.md](SECURITY.md) 私下报告，不要在公开 issue 中附带
凭据、可利用部署细节、私人对局记录或其他敏感数据。引用信息见
[CITATION.cff](CITATION.cff)。

## 进一步阅读

- [英文完整 README](README.md)：逐项实现、审计、训练和工具说明；
- [当前研究状态](docs/CURRENT_RESEARCH_STATE.md)：Generation 1、实验合同和续训交接；
- [贡献指南](CONTRIBUTING.md)：开发约定和提交要求；
- [第三方声明](THIRD_PARTY_NOTICES.md)：游戏内容和依赖的授权边界；
- [安全策略](SECURITY.md)：漏洞与敏感信息报告方式。
