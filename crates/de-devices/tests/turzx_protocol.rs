// SPDX-License-Identifier: GPL-3.0-or-later
use de_devices::turzx::protocol::{
    Command, ProtocolError, check_reply, des_encrypt_block, packet, plaintext,
};

#[test]
fn plaintext_matches_documented_examples() {
    // Beispiele aus TurzxOpenSource docs/win207-protocol.md (Zeitstempel 1 ms).
    let p = plaintext(&Command::Hello, 1).unwrap();
    assert_eq!(&p[..8], &[0x0A, 0x00, 0x1A, 0x6D, 0x01, 0x00, 0x00, 0x00]);
    assert!(p[8..].iter().all(|&b| b == 0));

    let p = plaintext(&Command::SetBrightness(60), 1).unwrap();
    assert_eq!(
        &p[..9],
        &[0x0E, 0x00, 0x1A, 0x6D, 0x01, 0x00, 0x00, 0x00, 0x3C]
    );

    let p = plaintext(&Command::ShowPng { len: 1024 }, 1).unwrap();
    assert_eq!(
        &p[..12],
        &[
            0x66, 0x00, 0x1A, 0x6D, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00
        ]
    );

    let p = plaintext(&Command::ShowJpeg { len: 0x0102_0304 }, 0x1122_3344).unwrap();
    assert_eq!(
        &p[..12],
        &[
            0x65, 0x00, 0x1A, 0x6D, 0x44, 0x33, 0x22, 0x11, 0x01, 0x02, 0x03, 0x04
        ]
    );
}

#[test]
fn des_known_answer() {
    // Klassischer DES-Testvektor.
    let key = hex::decode("133457799BBCDFF1").unwrap();
    let mut block = hex::decode("0123456789ABCDEF").unwrap();
    des_encrypt_block(
        key.as_slice().try_into().unwrap(),
        block.as_mut_slice().try_into().unwrap(),
    );
    assert_eq!(hex::encode_upper(block), "85E813540F0AB405");
}

#[test]
fn packet_layout() {
    let pk = packet(&Command::Hello, 1).unwrap();
    assert_eq!(pk.len(), 512);
    assert!(pk[504..510].iter().all(|&b| b == 0));
    assert_eq!(&pk[510..], &[0xA1, 0x1A]);
    // CBC: Block 0 = DES(k, P0 xor IV) mit IV = Schlüssel.
    let pt = plaintext(&Command::Hello, 1).unwrap();
    let key = *b"slv3tuzx";
    let mut b0 = [0u8; 8];
    for i in 0..8 {
        b0[i] = pt[i] ^ key[i];
    }
    des_encrypt_block(&key, &mut b0);
    assert_eq!(&pk[..8], &b0);
    // Letzter Block (496..504) enthält 4 Klartext-Bytes plus 4 Null-Bytes Padding.
    let mut last = [0u8; 8];
    last[..4].copy_from_slice(&pt[496..500]);
    for i in 0..8 {
        last[i] ^= pk[488 + i];
    }
    des_encrypt_block(&key, &mut last);
    assert_eq!(&pk[496..504], &last);
}

#[test]
fn brightness_above_100_is_rejected() {
    assert!(matches!(
        plaintext(&Command::SetBrightness(101), 1),
        Err(ProtocolError::Brightness(101))
    ));
}

#[test]
fn reply_echo_is_checked() {
    let mut ok = vec![0u8; 512];
    ok[0] = 10;
    ok[1] = 0xC8;
    ok[8..16].copy_from_slice(b"turzx_00");
    let r = check_reply(&Command::Hello, &ok).unwrap();
    assert_eq!(r.text_after_8(), "turzx_00");

    let mut wrong = ok.clone();
    wrong[0] = 14;
    assert!(matches!(
        check_reply(&Command::Hello, &wrong),
        Err(ProtocolError::Echo {
            expected: 10,
            got: 14
        })
    ));
    assert!(matches!(
        check_reply(&Command::Hello, &[]),
        Err(ProtocolError::Empty)
    ));
}
