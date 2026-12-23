/**
 * Tiny translation table: English is the source string, Chinese is looked up by
 * it. Notation names (BOCF, Veblen, 0-Y, DBMS, ω-Y, BTBMS) are the same in
 * both languages and are not listed here.
 */
export type Lang = 'en' | 'zh';

const ZH: Record<string, string> = {
    // status
    live: '实时',
    paused: '已暂停',
    ahead: '超前',
    reviewing: '回溯中',
    // top bar
    'Milestones (dev)': '里程碑（开发）',
    Settings: '设置',
    // hero
    'Current ordinal': '当前序数',
    'to next ordinal': '至下一个序数',
    'to next milestone': '至下一个里程碑',
    'until start': '后开始',
    // set time
    'Set time': '设置时间',
    mode: '模式',
    'set time': '设置时间',
    'your set time:': '你设置的时间：',
    'Follow the real clock. Your set time is kept and keeps running.':
        '跟随真实时钟。你设置的时间会保留并继续运行。',
    'Show the time you set': '显示你设置的时间',
    'set a moment, past or future': '设定某一时刻，过去或未来',
    'distance from now, into the': '与现在的距离，方向',
    past: '过去',
    future: '未来',
    'Reset time': '重置时间',
    'Reset clock': '重置时钟',
    'Each slider is one digit; pick the granularities you want above.':
        '每个滑块是一位数字；先在上面选好需要的粒度。',
    ago: '前',
    '0 seconds': '0 秒',
    // set-time units
    millennia: '千年',
    centuries: '百年',
    decades: '十年',
    years: '年',
    days: '天',
    hours: '小时',
    minutes: '分钟',
    seconds: '秒',
    // dev controls
    dev: '开发',
    speed: '速度',
    'offset (s)': '偏移（秒）',
    '0× freezes time; negative runs it backwards': '0× 冻结时间，负数为时间倒流',
    'Type a speed, e.g. 2.5 or -3': '输入速度，如 2.5 或 -3',
    Pause: '暂停',
    Resume: '继续',
    'Stop the clock; the speed is kept': '停止时钟；速度保持不变',
    'Resume at the speed shown': '以所示速度继续',
    // milestones
    Milestones: '里程碑',
    'Back to where the walk is': '回到行进位置',
    'jump to 10 real seconds before this landmark': '跳到该里程碑前 10 个现实秒',
    'Every landmark reached. The sequence keeps going.': '所有里程碑均已到达。序列仍在继续。',
    'unreachable — the walk never gets there': '不可达——行进永远不会到达',
    'of this stretch': '这一段',
    'Click to follow the walk again': '点击以重新跟随行进',
    'Click to look at this landmark': '点击查看该里程碑',
    never: '永不',
    'after start': '开始后',
    // search
    Search: '查找',
    Progress: '进度',
    List: '列表',
    'e.g. (0)(1)(1)': '例如 (0)(1)(1)',
    'when is this ordinal reached?': '这个序数何时到达？',
    'Marked level': '标记层级',
    'Marked parent': '标记父项',
    "read each entry as its column's level": '把每一项读作它所在列的层级',
    'read each entry as its parent column': '把每一项读作它的父项列',
    'Type an ordinal to find its moment.': '输入序数，查出它的到达时刻。',
    'not a standard ordinal — the walk never reaches it': '不是标准序数——行进永远不会到达',
    'Type a date to look around it.': '输入日期，查看它附近的序数。',
    'no ordinal in this window': '这个区间里没有序数',
    day: '日',
    hour: '小时',
    month: '月',
    year: '年',
    'the most remarkable ordinal in this hour': '这一小时里最显著的序数',
    'the most remarkable ordinal in this day': '这一天里最显著的序数',
    'the most remarkable ordinal in this month': '这个月里最显著的序数',
    'the most remarkable ordinal in this year': '这一年里最显著的序数',
    // stats
    'Running at': '运行于',
    Value: '值',
    'Level bars': '层级进度条',
    'Previous page': '上一页',
    'Next page': '下一页',
    // panels
    Panels: '面板',
    '+ Add panel': '+ 添加面板',
    Expand: '展开',
    Collapse: '折叠',
    'Drag to resize': '拖动调整大小',
    Remove: '移除',
    Copy: '复制',
    Copied: '已复制',
    'Back to the original size': '回到原始大小',
    // settings
    'Font family': '字体',
    'Font size': '字号',
    Language: '语言',
    'Default display mode': '默认显示模式',
    'Columns shown (0 = no limit)': '显示列数（0 = 不限制）',
    'Switch between elapsed and remaining time': '在已用时间和剩余时间之间切换',
    'Switch between next ordinal, next milestone and elapsed time': '在下一个序数、下一个里程碑和已用时间之间切换',
    'Extra columns are replaced by an ellipsis. Rendering cost grows with the column count, so a cap keeps the frame rate steady.':
        '超出的列会以省略号代替。渲染开销随列数增长，限制列数可以保持帧率稳定。',
    Close: '关闭',
    Auto: '自动',
    // credits
    Credits: '致谢',
    'The coders': '开发者',
    'The notation': '记号',
    'The inspiration': '灵感来源',
    'the idea': '提出理念',
    'the definition and the expander': '定义与展开器',
};

/** Translate an English UI string. Unknown strings pass through unchanged. */
export function translate(lang: Lang, text: string): string {
    return lang === 'zh' ? (ZH[text] ?? text) : text;
}
