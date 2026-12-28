// SPDX-License-Identifier: GPL-3.0-or-later
//! Structure of classes in `.turtheme` files of the TURZX app 4.2.1.3: class and field names with
//! their types, exactly as they appear in real theme files of this version (read out, not guessed).
//! The app only reads a theme if every class has exactly these fields.

/// Assembly in which a class resides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lib {
    /// `mscorlib` (without its own library record).
    Mscorlib,
    Usb,
    Drawing,
    WindowsBase,
    System,
}

/// Libraries with a number in the file.
pub(crate) const LIBS: [(Lib, i32, &str); 4] = [
    (
        Lib::Usb,
        2,
        "UsbMonitorL, Version=4.2.1.3, Culture=neutral, PublicKeyToken=null",
    ),
    (
        Lib::Drawing,
        3,
        "System.Drawing, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b03f5f7f11d50a3a",
    ),
    (
        Lib::WindowsBase,
        4,
        "WindowsBase, Version=3.0.0.0, Culture=Neutral, PublicKeyToken=31bf3856ad364e35",
    ),
    (
        Lib::System,
        5,
        "System, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089",
    ),
];

/// Field type (NRBF `BinaryTypeEnum` with additional specification).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Simple value; number = `PrimitiveTypeEnum` (1 bool, 2 byte, 6 float, 7 i16, 8 i32, 9 i64, 11
    /// single).
    Prim(u8),
    Str,
    SysClass(&'static str),
    Class(&'static str, Lib),
    StrArr,
    PrimArr(u8),
}

#[derive(Debug)]
pub(crate) struct Member {
    pub name: &'static str,
    pub kind: Kind,
}

#[derive(Debug)]
pub(crate) struct ClassDef {
    pub name: &'static str,
    pub lib: Lib,
    pub members: &'static [Member],
}

pub(crate) const THEME: ClassDef = ClassDef {
    name: "UsbMonitorL.Theme",
    lib: Lib::Usb,
    members: &[
        Member {
            name: "<setColor>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<frontColor>k__BackingField",
            kind: Kind::Class("System.Drawing.Color", Lib::Drawing),
        },
        Member {
            name: "<backColor>k__BackingField",
            kind: Kind::Class("System.Drawing.Color", Lib::Drawing),
        },
        Member {
            name: "<isVisualTheme>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<isTempTheme>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<isAidaTheme>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<isAidaTransparent>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<aidaLoadMark>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<reload>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<name>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<isLanscape>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<width>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<height>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<themePath>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<themePic>k__BackingField",
            kind: Kind::Class("System.Drawing.Bitmap", Lib::Drawing),
        },
        Member {
            name: "<videoPath>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<o_videoPath>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<videoTargetPath>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<videoName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<FrameRate>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<GraphList>k__BackingField",
            kind: Kind::Class(
                "System.Collections.ObjectModel.ObservableCollection`1[[UsbMonitorL.GraphItem, UsbMonitorL, Version=4.2.1.3, Culture=neutral, PublicKeyToken=null]]",
                Lib::WindowsBase,
            ),
        },
    ],
};

pub(crate) const OBS: ClassDef = ClassDef {
    name: "System.Collections.ObjectModel.ObservableCollection`1[[UsbMonitorL.GraphItem, UsbMonitorL, Version=4.2.1.3, Culture=neutral, PublicKeyToken=null]]",
    lib: Lib::WindowsBase,
    members: &[
        Member {
            name: "_monitor",
            kind: Kind::Class(
                "System.Collections.ObjectModel.ObservableCollection`1+SimpleMonitor[[UsbMonitorL.GraphItem, UsbMonitorL, Version=4.2.1.3, Culture=neutral, PublicKeyToken=null]]",
                Lib::WindowsBase,
            ),
        },
        Member {
            name: "Collection`1+items",
            kind: Kind::SysClass(
                "System.Collections.Generic.List`1[[UsbMonitorL.GraphItem, UsbMonitorL, Version=4.2.1.3, Culture=neutral, PublicKeyToken=null]]",
            ),
        },
    ],
};

pub(crate) const MONITOR: ClassDef = ClassDef {
    name: "System.Collections.ObjectModel.ObservableCollection`1+SimpleMonitor[[UsbMonitorL.GraphItem, UsbMonitorL, Version=4.2.1.3, Culture=neutral, PublicKeyToken=null]]",
    lib: Lib::WindowsBase,
    members: &[Member {
        name: "_busyCount",
        kind: Kind::Prim(8),
    }],
};

pub(crate) const ITEM_LIST: ClassDef = ClassDef {
    name: "System.Collections.Generic.List`1[[UsbMonitorL.GraphItem, UsbMonitorL, Version=4.2.1.3, Culture=neutral, PublicKeyToken=null]]",
    lib: Lib::Mscorlib,
    members: &[
        Member {
            name: "_items",
            kind: Kind::Class("UsbMonitorL.GraphItem[]", Lib::Usb),
        },
        Member {
            name: "_size",
            kind: Kind::Prim(8),
        },
        Member {
            name: "_version",
            kind: Kind::Prim(8),
        },
    ],
};

pub(crate) const STR_LIST: ClassDef = ClassDef {
    name: "System.Collections.Generic.List`1[[System.String, mscorlib, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089]]",
    lib: Lib::Mscorlib,
    members: &[
        Member {
            name: "_items",
            kind: Kind::StrArr,
        },
        Member {
            name: "_size",
            kind: Kind::Prim(8),
        },
        Member {
            name: "_version",
            kind: Kind::Prim(8),
        },
    ],
};

pub(crate) const QUEUE: ClassDef = ClassDef {
    name: "System.Collections.Generic.Queue`1[[System.String, mscorlib, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089]]",
    lib: Lib::System,
    members: &[
        Member {
            name: "_array",
            kind: Kind::StrArr,
        },
        Member {
            name: "_head",
            kind: Kind::Prim(8),
        },
        Member {
            name: "_tail",
            kind: Kind::Prim(8),
        },
        Member {
            name: "_size",
            kind: Kind::Prim(8),
        },
        Member {
            name: "_version",
            kind: Kind::Prim(8),
        },
    ],
};

pub(crate) const IMAGE: ClassDef = ClassDef {
    name: "UsbMonitorL.GraphImage",
    lib: Lib::Usb,
    members: &[
        Member {
            name: "step",
            kind: Kind::Prim(6),
        },
        Member {
            name: "<zoom_rate>k__BackingField",
            kind: Kind::Prim(6),
        },
        Member {
            name: "<bitmap>k__BackingField",
            kind: Kind::Class("System.Drawing.Bitmap", Lib::Drawing),
        },
        Member {
            name: "<O_bitmap>k__BackingField",
            kind: Kind::Class("System.Drawing.Bitmap", Lib::Drawing),
        },
        Member {
            name: "<ImgName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "GraphItem+<AcceptDataList>k__BackingField",
            kind: Kind::SysClass(
                "System.Collections.Generic.List`1[[System.String, mscorlib, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089]]",
            ),
        },
        Member {
            name: "GraphItem+<hide>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<useGradient>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<enabled>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<TypeName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "GraphItem+<SubTypeName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "GraphItem+_DisplayName",
            kind: Kind::Str,
        },
        Member {
            name: "GraphItem+<posX>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "GraphItem+<posY>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "GraphItem+<revert>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<fahrenheit>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<m_data>k__BackingField",
            kind: Kind::Class("UsbMonitorL.M_Data", Lib::Usb),
        },
        Member {
            name: "GraphItem+<fontConfig>k__BackingField",
            kind: Kind::Class("UsbMonitorL.FontConfig", Lib::Usb),
        },
    ],
};

pub(crate) const ITEM: ClassDef = ClassDef {
    name: "UsbMonitorL.GraphItem",
    lib: Lib::Usb,
    members: &[
        Member {
            name: "<AcceptDataList>k__BackingField",
            kind: Kind::SysClass(
                "System.Collections.Generic.List`1[[System.String, mscorlib, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089]]",
            ),
        },
        Member {
            name: "<hide>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<useGradient>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<enabled>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<TypeName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<SubTypeName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "_DisplayName",
            kind: Kind::Str,
        },
        Member {
            name: "<posX>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<posY>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<revert>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<fahrenheit>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<m_data>k__BackingField",
            kind: Kind::Class("UsbMonitorL.M_Data", Lib::Usb),
        },
        Member {
            name: "<fontConfig>k__BackingField",
            kind: Kind::Class("UsbMonitorL.FontConfig", Lib::Usb),
        },
    ],
};

pub(crate) const M_DATA: ClassDef = ClassDef {
    name: "UsbMonitorL.M_Data",
    lib: Lib::Usb,
    members: &[
        Member {
            name: "<content>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<DataQueue>k__BackingField",
            kind: Kind::Class(
                "System.Collections.Generic.Queue`1[[System.String, mscorlib, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089]]",
                Lib::System,
            ),
        },
        Member {
            name: "<queueLen>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<ShowUnit>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<DataName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<Sanma_Eng_Name>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<SubName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<b_DataName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<DisplayName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<Rate>k__BackingField",
            kind: Kind::Prim(6),
        },
        Member {
            name: "<ValueWithUnit>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "_Value",
            kind: Kind::Str,
        },
        Member {
            name: "_IsEnabled",
            kind: Kind::Prim(1),
        },
    ],
};

pub(crate) const FONT: ClassDef = ClassDef {
    name: "UsbMonitorL.FontConfig",
    lib: Lib::Usb,
    members: &[
        Member {
            name: "<isBold>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<name>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<size>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<interval>k__BackingField",
            kind: Kind::Prim(11),
        },
        Member {
            name: "<color>k__BackingField",
            kind: Kind::Class("System.Drawing.Color", Lib::Drawing),
        },
        Member {
            name: "<GrColor>k__BackingField",
            kind: Kind::Class("System.Drawing.Color", Lib::Drawing),
        },
        Member {
            name: "<GrDirection>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<alignment>k__BackingField",
            kind: Kind::Class("UsbMonitorL.TextAlignment", Lib::Usb),
        },
    ],
};

pub(crate) const ALIGN: ClassDef = ClassDef {
    name: "UsbMonitorL.TextAlignment",
    lib: Lib::Usb,
    members: &[
        Member {
            name: "<displayName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "<index>k__BackingField",
            kind: Kind::Prim(8),
        },
    ],
};

pub(crate) const STATUBAR: ClassDef = ClassDef {
    name: "UsbMonitorL.GraphStatuBar",
    lib: Lib::Usb,
    members: &[
        Member {
            name: "<direction>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<trBack>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<useGradient>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<fillBack>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<lineWidth>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<width>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<height>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<radius>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<FrontColor>k__BackingField",
            kind: Kind::Class("System.Drawing.Color", Lib::Drawing),
        },
        Member {
            name: "<FrontAlpha>k__BackingField",
            kind: Kind::Prim(2),
        },
        Member {
            name: "<BackColor>k__BackingField",
            kind: Kind::Class("System.Drawing.Color", Lib::Drawing),
        },
        Member {
            name: "<BackAlpha>k__BackingField",
            kind: Kind::Prim(2),
        },
        Member {
            name: "<GradientColor>k__BackingField",
            kind: Kind::Class("System.Drawing.Color", Lib::Drawing),
        },
        Member {
            name: "<useSubsection>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<SplitBlockWidth>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<SplitBlankWidth>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "GraphItem+<AcceptDataList>k__BackingField",
            kind: Kind::SysClass(
                "System.Collections.Generic.List`1[[System.String, mscorlib, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089]]",
            ),
        },
        Member {
            name: "GraphItem+<hide>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<useGradient>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<enabled>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<TypeName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "GraphItem+<SubTypeName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "GraphItem+_DisplayName",
            kind: Kind::Str,
        },
        Member {
            name: "GraphItem+<posX>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "GraphItem+<posY>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "GraphItem+<revert>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<fahrenheit>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<m_data>k__BackingField",
            kind: Kind::Class("UsbMonitorL.M_Data", Lib::Usb),
        },
        Member {
            name: "GraphItem+<fontConfig>k__BackingField",
            kind: Kind::Class("UsbMonitorL.FontConfig", Lib::Usb),
        },
    ],
};

pub(crate) const ARCHBAR: ClassDef = ClassDef {
    name: "UsbMonitorL.GraphArchBar",
    lib: Lib::Usb,
    members: &[
        Member {
            name: "<useBlock>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<revert>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<round>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<trBack>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<fillBack>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<archWidth>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<lineWidth>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<diameter>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<height>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<startPer>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<totalAngel>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<FrontColor>k__BackingField",
            kind: Kind::Class("System.Drawing.Color", Lib::Drawing),
        },
        Member {
            name: "<FrontAlpha>k__BackingField",
            kind: Kind::Prim(2),
        },
        Member {
            name: "<BackColor>k__BackingField",
            kind: Kind::Class("System.Drawing.Color", Lib::Drawing),
        },
        Member {
            name: "<BackAlpha>k__BackingField",
            kind: Kind::Prim(2),
        },
        Member {
            name: "<SplitBlockWidth>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<SplitBlankWidth>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "<HasRingBorder>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "<GradientColor>k__BackingField",
            kind: Kind::Class("System.Drawing.Color", Lib::Drawing),
        },
        Member {
            name: "GraphItem+<AcceptDataList>k__BackingField",
            kind: Kind::SysClass(
                "System.Collections.Generic.List`1[[System.String, mscorlib, Version=4.0.0.0, Culture=neutral, PublicKeyToken=b77a5c561934e089]]",
            ),
        },
        Member {
            name: "GraphItem+<hide>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<useGradient>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<enabled>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<TypeName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "GraphItem+<SubTypeName>k__BackingField",
            kind: Kind::Str,
        },
        Member {
            name: "GraphItem+_DisplayName",
            kind: Kind::Str,
        },
        Member {
            name: "GraphItem+<posX>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "GraphItem+<posY>k__BackingField",
            kind: Kind::Prim(8),
        },
        Member {
            name: "GraphItem+<revert>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<fahrenheit>k__BackingField",
            kind: Kind::Prim(1),
        },
        Member {
            name: "GraphItem+<m_data>k__BackingField",
            kind: Kind::Class("UsbMonitorL.M_Data", Lib::Usb),
        },
        Member {
            name: "GraphItem+<fontConfig>k__BackingField",
            kind: Kind::Class("UsbMonitorL.FontConfig", Lib::Usb),
        },
    ],
};

pub(crate) const COLOR: ClassDef = ClassDef {
    name: "System.Drawing.Color",
    lib: Lib::Drawing,
    members: &[
        Member {
            name: "name",
            kind: Kind::Str,
        },
        Member {
            name: "value",
            kind: Kind::Prim(9),
        },
        Member {
            name: "knownColor",
            kind: Kind::Prim(7),
        },
        Member {
            name: "state",
            kind: Kind::Prim(7),
        },
    ],
};

pub(crate) const BITMAP: ClassDef = ClassDef {
    name: "System.Drawing.Bitmap",
    lib: Lib::Drawing,
    members: &[Member {
        name: "Data",
        kind: Kind::PrimArr(2),
    }],
};
