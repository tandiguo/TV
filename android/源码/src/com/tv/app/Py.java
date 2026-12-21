package com.tv.app;

/** 频道名里出现的汉字 → 拼音首字母（与桌面版一致的简表，够了：站点清单用字都在里面） */
public final class Py {
    private Py() {
    }

    public static char of(char c) {
        switch (c) {
            case '安': case '奥': case '阿': return 'a';
            case '北': case '兵': case '伯': case '班': case '巴': case '播': return 'b';
            case '财': case '场': case '超': case '川': case '重': case '春': case '村': case '城':
            case '彩': case '车': case '产': case '藏': return 'c';
            case '道': case '第': case '地': case '电': case '东': case '大': case '定': case '动': return 'd';
            case '俄': case '儿': case '尔': return 'e';
            case '法': case '方': case '风': case '福': case '房': case '发': return 'f';
            case '高': case '贵': case '国': case '广': case '甘': case '桂': case '古': case '购': return 'g';
            case '海': case '黑': case '河': case '湖': case '徽': case '会': case '怀': case '合':
            case '化': case '华': case '环': case '沪': return 'h';
            case '江': case '京': case '津': case '建': case '吉': case '疆': case '际': case '军':
            case '纪': case '剧': case '教': case '技': case '健': case '界': case '精': case '旧':
            case '经': case '家': case '交': case '九': return 'j';
            case '科': case '康': case '克': case '口': case '开': case '看': return 'k';
            case '龙': case '辽': case '录': case '拉': case '林': case '理': case '鲁': case '论':
            case '旅': return 'l';
            case '蒙': case '们': case '美': case '民': case '贸': return 'm';
            case '南': case '宁': case '农': case '女': case '内': case '年': return 'n';
            case '品': case '频': case '匹': case '普': return 'p';
            case '庆': case '青': case '器': case '球': case '曲': case '区': case '清': case '全': return 'q';
            case '山': case '陕': case '苏': case '肃': case '视': case '赛': case '事': case '社':
            case '少': case '世': case '生': case '时': case '尚': case '深': case '四': case '色':
            case '市': case '商': case '石': case '水': case '书': return 's';
            case '台': case '体': case '天': case '通': case '图': case '特': return 't';
            case '卫': case '网': case '文': case '闻': case '湾': case '无': case '外': case '物': return 'w';
            case '西': case '新': case '夏': case '性': case '戏': case '县': case '学': case '消':
            case '乡': case '行': return 'x';
            case '一': case '音': case '育': case '语': case '英': case '牙': case '业': case '云':
            case '影': case '艺': case '与': case '央': case '阳': case '乐': case '游': case '娱': return 'y';
            case '综': case '浙': case '圳': case '州': case '中': case '指': case '足': case '子':
            case '自': case '政': case '资': case '专': return 'z';
            default: return 0;
        }
    }
}
