/** Sample content, in the page's language. The interface's own words are in i18n/. */
export const words = (language: string) => (language.startsWith('zh') ? zh : en);

const en = {
  home: { hello: 'Good evening, Mira', title: 'Lakeside', apps: ['Records', 'Planet', 'Planner', 'Trails'] },
  wall: {
    title: 'Components', save: 'Save trip', share: 'Share', skip: 'Skip', offline: 'Offline maps', offlineNote: 'Saved on this phone', pace: 'Pace', paceValue: '4 km/h',
    stay: 'Where to sleep', stays: [['hut', 'Mountain hut', 'Four beds left'], ['tent', 'Own tent', 'By the north shore'], ['inn', 'Inn', 'With breakfast']],
    people: 'Walkers', fewer: 'Fewer', more: 'More', meal: 'Packed lunch', dog: 'Bringing a dog', email: 'Email', hint: 'you@example.com', start: 'Start time', search: 'Search trails',
    steps: ['Route', 'Beds', 'Pay'], stepsLabel: 'Booking', wind: 'Wind on the ridge', windNote: 'Gusts of 60 km/h after four.', see: 'See forecast', date: 'First day',
    tags: ['Lake', 'Two days', 'Huts'], tagsLabel: 'Tags', table: 'Stages', cols: ['Stage', 'Length', 'Climb'], rows: [['To the shore', '9.4 km', '210 m'], ['Over the ridge', '8.2 km', '330 m'], ['Ferry path', '3.1 km', '40 m']],
    upload: 'Uploading photos', uploaded: '5 of 8', status: 'Huts', huts: [['North shore', 'Open', 'success'], ['Ridge', 'Nearly full', 'warning'], ['Old mill', 'Closed', 'danger']],
    badges: ['New', 'Easy', 'Popular', 'Closed'], tree: 'Files', files: ['Lakeside', 'Route', 'Packing list', 'Photos'], details: 'Booking', facts: [['Name', 'Mira Chen'], ['Nights', '2'], ['Total', '€84']], paid: 'Paid', state: 'Status',
    keys: [['Search', '⌘ K'], ['New trip', '⌘ N']], pages: 'Pages', page: 'Page', prev: 'Previous', next: 'Next', tabs: ['Route', 'Huts', 'Photos'], walk: 'Walked this week', walked: '26.4 km', up: 'Up 12% on last week', goals: 'Today', goal: ['Steps', 'Climb', 'Water'], msg: 'Shall we take the ridge?', msg2: 'Yes, before the wind.',
  },
  records: {
    title: 'New this week', note: 'Records, picked by hand', all: 'All', live: 'Live', quiet: 'Quiet', play: 'Play',
    items: [['arcs', 'Half Past Summer', 'The Parasols'], ['tide', 'Low Tide', 'Ines Moreau'], ['tiles', 'Courtyard', 'Tile & Wire'], ['bloom', 'Peony Season', 'Yuki Arai'], ['lines', 'Night Signal', 'Station Nine'], ['dunes', 'Warm Sand', 'Omar Haddad'], ['moons', 'Nine Moons', 'Lena Weiss'], ['sails', 'Regatta', 'The Boathouse'], ['weave', 'Loom', 'Sam Patel'], ['peaks', 'Ridge Line', 'Aiko Tanaka'], ['drops', 'First Rain', 'Moss Garden']],
  },
  chat: {
    title: 'Saturday walk', people: '4 people', day: 'Today', field: 'Message', hint: 'Write a message', details: 'Details',
    a: ['Lena Weiss', 'The forecast is clear until four.', 'Shall we take the ridge?'], b: 'Yes. I’ll bring the stove and the good coffee.',
    c: ['Sam Patel', 'I can drive. Meet at the east gate at eight?'], d: 'Perfect, see you there.', time: '18:42',
  },
  board: {
    title: 'The season', note: 'Trails around the lake, May to October', year: 'This year', last: 'Last year',
    stats: [['Walkers', '18,420', '12%', 'up'], ['Nights booked', '3,204', '8%', 'up'], ['Trails open', '46', '4%', 'up']],
    vs: 'on last year', visits: 'Walkers by month', months: ['May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct'],
    share: 'Where they start', starts: ['North shore', 'East gate', 'Old mill', 'Ferry'], total: 'Walkers', goals: 'Season goals', rings: ['Signs renewed', 'Bridges checked', 'Bins emptied'],
    hours: 'Busiest hours', week: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'],
  },
  week: { title: 'June', label: 'Trail team calendar', events: ['Bridge check', 'Volunteer briefing', 'New signs, north shore', 'School visit', 'Repair day', 'Night walk'], room: ['Old mill', 'Boathouse', '', 'East gate', '', 'Ferry'] },
};

const zh: typeof en = {
  home: { hello: '晚上好，林晓', title: '湖畔', apps: ['唱片店', '星球', '日程', '步道'] },
  wall: {
    title: '组件', save: '保存行程', share: '分享', skip: '跳过', offline: '离线地图', offlineNote: '已存到这部手机', pace: '配速', paceValue: '4 公里/时',
    stay: '住在哪里', stays: [['hut', '山间小屋', '还剩四个床位'], ['tent', '自带帐篷', '北岸湖边'], ['inn', '客栈', '含早餐']],
    people: '人数', fewer: '减少', more: '增加', meal: '便当午餐', dog: '带狗同行', email: '邮箱', hint: 'you@example.com', start: '出发时间', search: '搜索步道',
    steps: ['路线', '床位', '付款'], stepsLabel: '预订', wind: '山脊有大风', windNote: '四点后阵风可达 60 公里/时。', see: '查看天气', date: '第一天',
    tags: ['湖边', '两天', '小屋'], tagsLabel: '标签', table: '路段', cols: ['路段', '长度', '爬升'], rows: [['到湖岸', '9.4 公里', '210 米'], ['翻过山脊', '8.2 公里', '330 米'], ['渡口小路', '3.1 公里', '40 米']],
    upload: '正在上传照片', uploaded: '5 / 8', status: '小屋', huts: [['北岸', '开放', 'success'], ['山脊', '将满', 'warning'], ['老磨坊', '关闭', 'danger']],
    badges: ['新', '轻松', '热门', '关闭'], tree: '文件', files: ['湖畔环线', '路线', '行李清单', '照片'], details: '预订', facts: [['姓名', '林晓'], ['晚数', '2'], ['合计', '¥680']], paid: '已付款', state: '状态',
    keys: [['搜索', '⌘ K'], ['新建行程', '⌘ N']], pages: '页码', page: '第', prev: '上一页', next: '下一页', tabs: ['路线', '小屋', '照片'], walk: '本周步行', walked: '26.4 公里', up: '比上周多 12%', goals: '今天', goal: ['步数', '爬升', '饮水'], msg: '要不要走山脊那条线？', msg2: '好，赶在起风前。',
  },
  records: {
    title: '本周新碟', note: '逐张挑选的唱片', all: '全部', live: '现场', quiet: '安静', play: '播放',
    items: [['arcs', '夏天过了一半', '遮阳伞'], ['tide', '退潮', '林晓'], ['tiles', '天井', '砖与线'], ['bloom', '芍药季', '周雨桐'], ['lines', '夜间信号', '第九站'], ['dunes', '温热的沙', '沈一川'], ['moons', '九个月亮', '顾宁'], ['sails', '帆船赛', '船屋'], ['weave', '织机', '王雨桐'], ['peaks', '山脊线', '周航'], ['drops', '第一场雨', '苔园']],
  },
  chat: {
    title: '周六徒步', people: '4 人', day: '今天', field: '消息', hint: '写点什么', details: '详情',
    a: ['林晓', '四点前都是晴天。', '要不要走山脊那条线？'], b: '好啊，炉子和好咖啡我来带。',
    c: ['周航', '我开车，早上八点在东门见？'], d: '没问题，到时候见。', time: '18:42',
  },
  board: {
    title: '本季概览', note: '环湖步道，五月至十月', year: '今年', last: '去年',
    stats: [['徒步人次', '18,420', '12%', 'up'], ['过夜预订', '3,204', '8%', 'up'], ['开放步道', '46', '4%', 'up']],
    vs: '较去年', visits: '每月徒步人次', months: ['5 月', '6 月', '7 月', '8 月', '9 月', '10 月'],
    share: '从哪里出发', starts: ['北岸', '东门', '老磨坊', '渡口'], total: '人次', goals: '本季目标', rings: ['更换路牌', '检查桥梁', '清理垃圾箱'],
    hours: '最热闹的时段', week: ['周一', '周二', '周三', '周四', '周五', '周六', '周日'],
  },
  week: { title: '六月', label: '步道组日程', events: ['桥梁检查', '志愿者说明会', '北岸更换路牌', '学校参观', '维修日', '夜间徒步'], room: ['老磨坊', '船屋', '', '东门', '', '渡口'] },
};
