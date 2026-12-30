use sha2::{Digest, Sha256};
use solana_instruction::{AccountMeta, Instruction};
use solana_pubkey::Pubkey;

use crate::crypto::validate_digest;
use crate::error::{Error, Result};

/// Deployed Kevred index program.
pub const PROGRAM_ID: &str = "CmJqAgVaDAuCRY2PcRQbhB31SWW3sbWWfMpeW5PisngE";
pub const IMAGE_SEED: &[u8] = b"image";
pub const SYSTEM_PROGRAM_ID: &str = "11111111111111111111111111111111";

const ACCOUNT_DISCRIMINATOR_LEN: usize = 8;
const RECORD_LEN: usize = ACCOUNT_DISCRIMINATOR_LEN + 32 + 32 + 8 + 1;

/// On-chain index entry for one image digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRecord {
    pub digest: [u8; 32],
    pub signer: Pubkey,
    pub signed_at: i64,
    pub bump: u8,
}

pub fn program_id() -> Pubkey {
    PROGRAM_ID.parse().expect("valid program id")
}

pub fn system_program_id() -> Pubkey {
    SYSTEM_PROGRAM_ID.parse().expect("valid system program id")
}

pub fn digest_bytes(digest: &str) -> Result<[u8; 32]> {
    validate_digest(digest)?;
    let hex = digest.strip_prefix("sha256:").expect("validated digest");
    let bytes =
        hex::decode(hex).map_err(|_| Error::msg(format!("invalid sha256 digest '{digest}'")))?;
    bytes
        .try_into()
        .map_err(|_| Error::msg(format!("invalid sha256 digest '{digest}'")))
}

pub fn digest_string(digest: &[u8; 32]) -> String {
    format!("sha256:{}", hex::encode(digest))
}

pub fn record_address(digest: &[u8; 32]) -> (Pubkey, u8) {
    Pubkey::find_program_address(&[IMAGE_SEED, digest], &program_id())
}

pub fn account_discriminator() -> [u8; 8] {
    discriminator("account:ImageRecord")
}

pub fn register_discriminator() -> [u8; 8] {
    discriminator("global:register")
}

pub fn encode_record(record: &ImageRecord) -> Vec<u8> {
    let mut data = Vec::with_capacity(RECORD_LEN);
    data.extend_from_slice(&account_discriminator());
    data.extend_from_slice(&record.digest);
    data.extend_from_slice(record.signer.as_ref());
    data.extend_from_slice(&record.signed_at.to_le_bytes());
    data.push(record.bump);
    data
}

pub fn decode_record(
    owner: &Pubkey,
    data: &[u8],
    expected_digest: &[u8; 32],
) -> Result<ImageRecord> {
    if owner != &program_id() {
        return Err(Error::msg(format!(
            "index account is owned by {owner}, expected {}",
            program_id()
        )));
    }
    if data.len() < RECORD_LEN {
        return Err(Error::msg("index account data is too short"));
    }
    if data[..ACCOUNT_DISCRIMINATOR_LEN] != account_discriminator() {
        return Err(Error::msg(
            "index account discriminator does not match ImageRecord",
        ));
    }

    let mut digest = [0u8; 32];
    digest.copy_from_slice(&data[8..40]);
    if &digest != expected_digest {
        return Err(Error::msg("index account digest does not match the image"));
    }

    let signer = Pubkey::try_from(&data[40..72])
        .map_err(|_| Error::msg("index account contains an invalid signer"))?;
    let mut signed_at_bytes = [0u8; 8];
    signed_at_bytes.copy_from_slice(&data[72..80]);
    let signed_at = i64::from_le_bytes(signed_at_bytes);
    let bump = data[80];
    let (_, expected_bump) = record_address(&digest);
    if bump != expected_bump {
        return Err(Error::msg("index account bump does not match the PDA"));
    }

    Ok(ImageRecord {
        digest,
        signer,
        signed_at,
        bump,
    })
}

pub fn register_instruction(signer: &Pubkey, digest: &[u8; 32]) -> Instruction {
    let (record, _) = record_address(digest);
    let mut data = Vec::with_capacity(40);
    data.extend_from_slice(&register_discriminator());
    data.extend_from_slice(digest);

    Instruction::new_with_bytes(
        program_id(),
        &data,
        vec![
            AccountMeta::new(*signer, true),
            AccountMeta::new(record, false),
            AccountMeta::new_readonly(system_program_id(), false),
        ],
    )
}

fn discriminator(name: &str) -> [u8; 8] {
    let hash = Sha256::digest(name.as_bytes());
    let mut out = [0u8; 8];
    out.copy_from_slice(&hash[..8]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discriminators_match_the_idl() {
        assert_eq!(
            register_discriminator(),
            [211, 124, 67, 15, 211, 194, 178, 240]
        );
        assert_eq!(
            account_discriminator(),
            [70, 167, 89, 201, 178, 68, 156, 235]
        );
    }

    #[test]
    fn record_round_trip() {
        let digest =
            digest_bytes("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
                .unwrap();
        let (pda, bump) = record_address(&digest);
        let record = ImageRecord {
            digest,
            signer: "CEqKsJNiNW5UwtKEdLdx5xHT7hBGo3R1GjuSZGt78ax7"
                .parse()
                .unwrap(),
            signed_at: 1_704_067_200,
            bump,
        };
        let decoded = decode_record(&program_id(), &encode_record(&record), &digest).unwrap();
        assert_eq!(decoded, record);
        assert_eq!(pda, record_address(&digest).0);
    }
}
