use anchor_lang::prelude::*;

declare_id!("CmJqAgVaDAuCRY2PcRQbhB31SWW3sbWWfMpeW5PisngE");

pub const IMAGE_SEED: &[u8] = b"image";

#[program]
pub mod kevred_program {
    use super::*;

    /// Record that `signer` published `digest`. The first writer wins.
    pub fn register(ctx: Context<Register>, digest: [u8; 32]) -> Result<()> {
        require!(digest != [0u8; 32], KevredError::InvalidDigest);

        let record = &mut ctx.accounts.record;
        record.digest = digest;
        record.signer = ctx.accounts.signer.key();
        record.signed_at = Clock::get()?.unix_timestamp;
        record.bump = ctx.bumps.record;
        Ok(())
    }
}

#[derive(Accounts)]
#[instruction(digest: [u8; 32])]
pub struct Register<'info> {
    #[account(mut)]
    pub signer: Signer<'info>,

    #[account(
        init,
        payer = signer,
        space = 8 + ImageRecord::INIT_SPACE,
        seeds = [IMAGE_SEED, digest.as_ref()],
        bump
    )]
    pub record: Account<'info, ImageRecord>,

    pub system_program: Program<'info, System>,
}

/// On-chain index entry for one image digest.
#[account]
#[derive(InitSpace)]
pub struct ImageRecord {
    pub digest: [u8; 32],
    pub signer: Pubkey,
    pub signed_at: i64,
    pub bump: u8,
}

#[error_code]
pub enum KevredError {
    #[msg("digest must be a non-zero sha256 value")]
    InvalidDigest,
}
